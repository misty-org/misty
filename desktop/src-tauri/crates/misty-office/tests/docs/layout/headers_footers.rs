use misty_office::docs::layout::block::BlockFragment;
use misty_office::docs::layout::compose::compose_page;
use misty_office::docs::layout::display::PaintItem;
use misty_office::docs::layout::flow::{build_galley, flow_header_footer};
use misty_office::docs::layout::paginate::{PageConfig, paginate, repaginate, resolve_fields};
use misty_office::docs::layout::running::{HeaderFooter, RunningContent, place_running_content};
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::layout::text::{FieldKind, LineShaper};
use misty_office::docs::layout::units::{Size, Twip};
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::{
    BlockNode, DefinitionMap, Definitions, Document, Drawing, Extent, Field, GridColumn,
    InlineNode, MediaId, MediaReference, Paragraph, ParagraphProperties, Run, RunProperties,
    SectionId, Table, TableCell, TableCellProperties, TableProperties, TableRow,
    TableRowProperties,
};

const PAGE_W: i32 = 12_240;
const PAGE_H: i32 = 15_840;
const MARGIN: i32 = 1_440;
const WIDTH: Twip = Twip(PAGE_W - 2 * MARGIN);

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).unwrap()
}

fn run(id: u64, text: &str) -> InlineNode {
    InlineNode::Run(Run {
        id: node(id),
        properties: RunProperties::default().into(),
        text: text.to_owned(),
    })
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

fn paragraph(id: u64, inlines: Vec<InlineNode>) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id: node(id),
        properties: ParagraphProperties::default().into(),
        inlines,
    })
}

fn page_break(id: u64, text: &str) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id: node(id),
        properties: ParagraphProperties {
            page_break_before: Some(true),
            ..ParagraphProperties::default()
        }
        .into(),
        inlines: vec![run(id + 1, text)],
    })
}

fn document(body: Vec<BlockNode>) -> Document {
    Document::new(node(1), body, Definitions::default()).unwrap()
}

fn base_config(header_height: Twip, footer_height: Twip) -> PageConfig {
    PageConfig {
        section: SectionId::new(node(9)),
        page_size: Size::new(Twip(PAGE_W), Twip(PAGE_H)),
        margin_top: Twip(MARGIN),
        margin_bottom: Twip(MARGIN),
        margin_start: Twip(MARGIN),
        margin_end: Twip(MARGIN),
        header_distance: Twip(MARGIN),
        footer_distance: Twip(MARGIN),
        header_height,
        footer_height,
    }
}

fn flow_one(doc: &Document, shaper: &dyn LineShaper, block: BlockNode) -> Vec<BlockFragment> {
    flow_header_footer(doc, &[block], shaper, WIDTH)
}

fn field_values(
    placed: &[misty_office::docs::layout::page::PlacedFragment],
) -> (Option<String>, Option<String>) {
    let mut page = None;
    let mut numpages = None;
    for pf in placed {
        if let BlockFragment::Paragraph { lines, .. } = &pf.fragment {
            for line in &lines.lines {
                for f in &line.fields {
                    match f.kind {
                        FieldKind::Page => page = Some(f.value.clone()),
                        FieldKind::NumPages => numpages = Some(f.value.clone()),
                        FieldKind::Passthrough => {}
                    }
                }
            }
        }
    }
    (page, numpages)
}

#[test]
fn a_running_header_and_footer_paint_on_every_page_and_shrink_the_body() {
    let shaper = ParleyShaper::new();
    let doc = document(vec![
        paragraph(100, vec![run(101, "Body one")]),
        page_break(110, "Body two"),
        page_break(120, "Body three"),
    ]);

    let header = flow_one(&doc, &shaper, paragraph(200, vec![run(201, "The header")]));
    let footer = flow_one(&doc, &shaper, paragraph(210, vec![run(211, "The footer")]));
    let running = RunningContent {
        header: HeaderFooter {
            default: header,
            ..HeaderFooter::default()
        },
        footer: HeaderFooter {
            default: footer,
            ..HeaderFooter::default()
        },
        title_page: false,
        even_and_odd: false,
    };
    let (hh, fh) = running.band_heights();
    assert!(hh.raw() > 0 && fh.raw() > 0, "the bands have real height");
    let config = base_config(hh, fh);

    let plain = base_config(Twip::ZERO, Twip::ZERO);
    let reduced = config.content_area();
    let full = plain.content_area();
    assert_eq!(
        reduced.origin.y,
        full.origin.y + hh,
        "body starts below the header"
    );
    assert_eq!(
        reduced.size.height,
        full.size.height - hh - fh,
        "body height is reduced by both bands"
    );

    let galley = build_galley(&doc, &shaper, WIDTH);
    let mut layout = paginate(&galley, &config);
    place_running_content(&mut layout, &running, &config);
    resolve_fields(&mut layout, &shaper);

    assert_eq!(layout.page_count(), 3);
    let header_band = config.header_band();
    let footer_band = config.footer_band();
    for page in &layout.pages {
        assert!(!page.header.is_empty(), "page {} has a header", page.number);
        assert!(!page.footer.is_empty(), "page {} has a footer", page.number);
        assert_eq!(page.header[0].rect.origin.y, header_band.origin.y);
        assert_eq!(page.footer[0].rect.origin.y, footer_band.origin.y);
        for placed in &page.placed {
            assert!(placed.rect.origin.y >= config.content_area().origin.y);
        }
        let list = compose_page(page);
        let glyph_ys: Vec<i32> = list
            .items
            .iter()
            .filter_map(|i| match i {
                PaintItem::Glyphs { run } => Some(run.origin.y.raw()),
                _ => None,
            })
            .collect();
        assert!(
            glyph_ys
                .iter()
                .any(|y| *y < config.content_area().origin.y.raw()),
            "some header glyph paints above the body"
        );
        assert!(
            glyph_ys.iter().any(|y| *y >= footer_band.origin.y.raw()),
            "some footer glyph paints in the footer band"
        );
    }
}

#[test]
fn title_page_uses_the_first_page_header() {
    let shaper = ParleyShaper::new();
    let doc = document(vec![
        paragraph(100, vec![run(101, "One")]),
        page_break(110, "Two"),
    ]);
    let default = flow_one(
        &doc,
        &shaper,
        paragraph(200, vec![run(201, "Default header")]),
    );
    let first = flow_one(
        &doc,
        &shaper,
        paragraph(210, vec![run(211, "First page header")]),
    );
    let running = RunningContent {
        header: HeaderFooter {
            default,
            first,
            ..HeaderFooter::default()
        },
        footer: HeaderFooter::default(),
        title_page: true,
        even_and_odd: false,
    };
    let (hh, fh) = running.band_heights();
    let config = base_config(hh, fh);
    let galley = build_galley(&doc, &shaper, WIDTH);
    let mut layout = paginate(&galley, &config);
    place_running_content(&mut layout, &running, &config);
    resolve_fields(&mut layout, &shaper);

    assert_eq!(layout.pages[0].header[0].fragment.node_id(), node(210));
    assert_eq!(layout.pages[1].header[0].fragment.node_id(), node(200));
}

#[test]
fn even_and_odd_headers_alternate() {
    let shaper = ParleyShaper::new();
    let doc = document(vec![
        paragraph(100, vec![run(101, "One")]),
        page_break(110, "Two"),
        page_break(120, "Three"),
        page_break(130, "Four"),
    ]);
    let default = flow_one(&doc, &shaper, paragraph(200, vec![run(201, "Odd header")]));
    let even = flow_one(&doc, &shaper, paragraph(210, vec![run(211, "Even header")]));
    let running = RunningContent {
        header: HeaderFooter {
            default,
            even,
            ..HeaderFooter::default()
        },
        footer: HeaderFooter::default(),
        title_page: false,
        even_and_odd: true,
    };
    let (hh, fh) = running.band_heights();
    let config = base_config(hh, fh);
    let galley = build_galley(&doc, &shaper, WIDTH);
    let mut layout = paginate(&galley, &config);
    place_running_content(&mut layout, &running, &config);
    resolve_fields(&mut layout, &shaper);

    assert_eq!(layout.page_count(), 4);
    assert_eq!(layout.pages[0].header[0].fragment.node_id(), node(200));
    assert_eq!(layout.pages[1].header[0].fragment.node_id(), node(210));
    assert_eq!(layout.pages[2].header[0].fragment.node_id(), node(200));
    assert_eq!(layout.pages[3].header[0].fragment.node_id(), node(210));
}

fn page_of_y_footer(doc: &Document, shaper: &dyn LineShaper) -> Vec<BlockFragment> {
    let para = paragraph(
        300,
        vec![
            run(301, "Page "),
            field(310, "PAGE", "1"),
            run(320, " of "),
            field(330, "NUMPAGES", "1"),
        ],
    );
    flow_one(doc, shaper, para)
}

#[test]
fn page_x_of_y_footer_resolves_per_page() {
    let shaper = ParleyShaper::new();
    let doc = document(vec![
        paragraph(100, vec![run(101, "One")]),
        page_break(110, "Two"),
        page_break(120, "Three"),
    ]);
    let footer = page_of_y_footer(&doc, &shaper);
    let running = RunningContent {
        header: HeaderFooter::default(),
        footer: HeaderFooter {
            default: footer,
            ..HeaderFooter::default()
        },
        title_page: false,
        even_and_odd: false,
    };
    let (hh, fh) = running.band_heights();
    assert!(fh.raw() > 0, "the footer band has height");
    let config = base_config(hh, fh);
    let galley = build_galley(&doc, &shaper, WIDTH);
    let mut layout = paginate(&galley, &config);
    place_running_content(&mut layout, &running, &config);
    resolve_fields(&mut layout, &shaper);

    let total = layout.page_count();
    assert_eq!(total, 3);
    for page in &layout.pages {
        let (p, n) = field_values(&page.footer);
        assert_eq!(p.as_deref(), Some(page.number.to_string().as_str()));
        assert_eq!(
            n.as_deref(),
            Some("3"),
            "NUMPAGES equals the total page count"
        );
    }
}

fn full_layout(
    galley: &[BlockFragment],
    running: &RunningContent,
    config: &PageConfig,
    shaper: &dyn LineShaper,
) -> misty_office::docs::layout::page::PaginatedLayout {
    let mut layout = paginate(galley, config);
    place_running_content(&mut layout, running, config);
    resolve_fields(&mut layout, shaper);
    layout
}

#[test]
fn repaginate_equals_paginate_with_headers_footers_and_fields() {
    let shaper = ParleyShaper::new();

    let body = |extra: bool| {
        let mut b = vec![paragraph(100, vec![run(101, "One")])];
        b.push(page_break(110, "Two"));
        b.push(page_break(120, "Three"));
        b.push(page_break(130, "Four"));
        b.push(page_break(140, "Five"));
        if extra {
            b.push(page_break(150, "Six"));
        }
        b
    };
    let doc_prev = document(body(false));
    let doc_new = document(body(true));

    let footer = page_of_y_footer(&doc_prev, &shaper);
    let running = RunningContent {
        header: HeaderFooter::default(),
        footer: HeaderFooter {
            default: footer,
            ..HeaderFooter::default()
        },
        title_page: false,
        even_and_odd: false,
    };
    let (hh, fh) = running.band_heights();
    let config = base_config(hh, fh);

    let prev_galley = build_galley(&doc_prev, &shaper, WIDTH);
    let new_galley = build_galley(&doc_new, &shaper, WIDTH);

    let prev_layout = full_layout(&prev_galley, &running, &config, &shaper);
    assert_eq!(prev_layout.page_count(), 5);

    let mut inc = repaginate(&prev_layout, &prev_galley, &new_galley, &config);
    place_running_content(&mut inc, &running, &config);
    resolve_fields(&mut inc, &shaper);

    let full = full_layout(&new_galley, &running, &config, &shaper);

    assert_eq!(
        inc, full,
        "repaginate == paginate with running content + fields"
    );
    assert_eq!(inc.page_count(), 6);

    for page in &inc.pages {
        let (p, n) = field_values(&page.footer);
        assert_eq!(p.as_deref(), Some(page.number.to_string().as_str()));
        assert_eq!(n.as_deref(), Some("6"), "reused pages get the new NUMPAGES");
    }
}

#[test]
fn multi_digit_page_numbers_reflow_the_trailing_text() {
    let shaper = ParleyShaper::new();
    let mut body = vec![paragraph(100, vec![run(101, "p1")])];
    for i in 1..12u64 {
        body.push(page_break(200 + i * 2, "p"));
    }
    let doc = document(body);
    let footer = page_of_y_footer(&doc, &shaper);
    let running = RunningContent {
        header: HeaderFooter::default(),
        footer: HeaderFooter {
            default: footer,
            ..HeaderFooter::default()
        },
        title_page: false,
        even_and_odd: false,
    };
    let (hh, fh) = running.band_heights();
    let config = base_config(hh, fh);
    let galley = build_galley(&doc, &shaper, WIDTH);
    let mut layout = paginate(&galley, &config);
    place_running_content(&mut layout, &running, &config);
    resolve_fields(&mut layout, &shaper);

    assert_eq!(layout.page_count(), 12);
    for page in &layout.pages {
        let (p, n) = field_values(&page.footer);
        assert_eq!(p.as_deref(), Some(page.number.to_string().as_str()));
        assert_eq!(n.as_deref(), Some("12"));
        let BlockFragment::Paragraph { lines, .. } = &page.footer[0].fragment else {
            panic!("footer paragraph");
        };
        let line = &lines.lines[0];
        let page_field = line
            .fields
            .iter()
            .find(|f| f.kind == FieldKind::Page)
            .unwrap();
        let field_run = &line.runs[page_field.run as usize];
        let field_end = field_run.origin.x.raw()
            + field_run
                .glyphs
                .iter()
                .map(|g| g.advance.raw())
                .sum::<i32>();
        let next_run = &line.runs[page_field.run as usize + 1];
        assert_eq!(
            next_run.origin.x.raw(),
            field_end,
            "the run after PAGE is contiguous on page {}",
            page.number
        );
    }
}

#[test]
fn a_body_page_field_resolves() {
    let shaper = ParleyShaper::new();
    let doc = document(vec![
        paragraph(100, vec![run(101, "Section "), field(102, "PAGE", "1")]),
        page_break(110, "next"),
    ]);
    let config = base_config(Twip::ZERO, Twip::ZERO);
    let galley = build_galley(&doc, &shaper, WIDTH);
    let mut layout = paginate(&galley, &config);
    resolve_fields(&mut layout, &shaper);
    let (p, _) = field_values(&layout.pages[0].placed);
    assert_eq!(p.as_deref(), Some("1"));
}

#[test]
fn a_header_can_contain_an_inline_image() {
    let shaper = ParleyShaper::new();
    let media_id = MediaId::new(node(70));
    let mut media = DefinitionMap::default();
    media.insert(
        media_id,
        MediaReference {
            relationship_id: "rId7".to_owned(),
            media_type: "image/png".to_owned(),
            part_name: "word/media/logo.png".to_owned(),
        },
    );
    let definitions = Definitions {
        media,
        ..Definitions::default()
    };
    let doc = Document::new(
        node(1),
        vec![paragraph(100, vec![run(101, "Body")])],
        definitions,
    )
    .unwrap();

    let header_block = BlockNode::Paragraph(Paragraph {
        id: node(200),
        properties: ParagraphProperties::default().into(),
        inlines: vec![InlineNode::Drawing(Box::new(Drawing {
            hyperlink: None,
            opacity: None,
            id: node(201),
            media: media_id,
            extent: Some(Extent {
                width_emu: 190_500,
                height_emu: 127_000,
            }),
            descr: None,
            crop: None,
            border: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
        }))],
    });
    let header = flow_header_footer(&doc, &[header_block], &shaper, WIDTH);
    let running = RunningContent {
        header: HeaderFooter {
            default: header,
            ..HeaderFooter::default()
        },
        footer: HeaderFooter::default(),
        title_page: false,
        even_and_odd: false,
    };
    let (hh, fh) = running.band_heights();
    assert!(hh.raw() >= 200, "the header band fits the image: {hh:?}");
    let config = base_config(hh, fh);
    let galley = build_galley(&doc, &shaper, WIDTH);
    let mut layout = paginate(&galley, &config);
    place_running_content(&mut layout, &running, &config);
    resolve_fields(&mut layout, &shaper);

    let page = &layout.pages[0];
    let list = compose_page(page);
    let body_top = config.content_area().origin.y.raw();
    let img = list
        .items
        .iter()
        .find_map(|i| match i {
            PaintItem::Image { media, rect, .. } if media == "word/media/logo.png" => Some(*rect),
            _ => None,
        })
        .expect("the header image paints");
    assert_eq!(img.size, Size::new(Twip(300), Twip(200)));
    assert!(
        img.origin.y.raw() < body_top,
        "the header image paints above the body"
    );
}

#[test]
fn a_header_can_contain_a_nested_table() {
    let shaper = ParleyShaper::new();
    let doc = document(vec![paragraph(100, vec![run(101, "Body")])]);

    let inner = Table {
        id: node(230),
        grid: vec![GridColumn {
            width_twips: Some(2000),
        }],
        grid_change: None,
        properties: TableProperties::default(),
        rows: vec![TableRow {
            id: node(231),
            properties: TableRowProperties::default(),
            cells: vec![TableCell {
                id: node(232),
                properties: TableCellProperties::default(),
                blocks: vec![paragraph(233, vec![run(234, "inner")])],
            }],
        }],
    };
    let outer = BlockNode::Table(Box::new(Table {
        id: node(220),
        grid: vec![GridColumn {
            width_twips: Some(4000),
        }],
        grid_change: None,
        properties: TableProperties::default(),
        rows: vec![TableRow {
            id: node(221),
            properties: TableRowProperties::default(),
            cells: vec![TableCell {
                id: node(222),
                properties: TableCellProperties::default(),
                blocks: vec![BlockNode::Table(Box::new(inner))],
            }],
        }],
    }));
    let header = flow_header_footer(&doc, &[outer], &shaper, WIDTH);

    let BlockFragment::TableRow { cells, .. } = &header[0] else {
        panic!("the header table flowed to a row fragment");
    };
    assert!(
        cells[0]
            .blocks
            .iter()
            .any(|b| matches!(b, BlockFragment::TableRow { .. })),
        "the outer cell holds the nested table's row"
    );

    let running = RunningContent {
        header: HeaderFooter {
            default: header,
            ..HeaderFooter::default()
        },
        footer: HeaderFooter::default(),
        title_page: false,
        even_and_odd: false,
    };
    let (hh, fh) = running.band_heights();
    let config = base_config(hh, fh);
    let galley = build_galley(&doc, &shaper, WIDTH);
    let mut layout = paginate(&galley, &config);
    place_running_content(&mut layout, &running, &config);
    resolve_fields(&mut layout, &shaper);

    let page = &layout.pages[0];
    let band_top = config.header_band().origin.y.raw();
    let body_top = config.content_area().origin.y.raw();
    let list = compose_page(page);
    let content_in_header = list.items.iter().any(|i| {
        let y = match i {
            PaintItem::Rect { rect, .. } | PaintItem::Image { rect, .. } => {
                Some(rect.origin.y.raw())
            }
            PaintItem::Glyphs { run } => Some(run.origin.y.raw()),
            _ => None,
        };
        y.is_some_and(|y| y >= band_top && y < body_top)
    });
    assert!(
        content_in_header,
        "the header table's content paints in the band"
    );
}

#[test]
fn resolve_fields_is_idempotent() {
    let shaper = ParleyShaper::new();
    let doc = document(vec![
        paragraph(100, vec![run(101, "One")]),
        page_break(110, "Two"),
    ]);
    let footer = page_of_y_footer(&doc, &shaper);
    let running = RunningContent {
        header: HeaderFooter::default(),
        footer: HeaderFooter {
            default: footer,
            ..HeaderFooter::default()
        },
        title_page: false,
        even_and_odd: false,
    };
    let (hh, fh) = running.band_heights();
    let config = base_config(hh, fh);
    let galley = build_galley(&doc, &shaper, WIDTH);
    let mut once = paginate(&galley, &config);
    place_running_content(&mut once, &running, &config);
    resolve_fields(&mut once, &shaper);
    let mut twice = once.clone();
    resolve_fields(&mut twice, &shaper);
    assert_eq!(once, twice, "running the field pass again changes nothing");
}
