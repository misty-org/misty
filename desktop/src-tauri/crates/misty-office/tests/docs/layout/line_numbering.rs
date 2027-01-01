use misty_office::docs::layout::compose::compose_page;
use misty_office::docs::layout::display::PaintItem;
use misty_office::docs::layout::document_layout::paginate_document;
use misty_office::docs::layout::page::{Page, PaginatedLayout};
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::{
    BlockNode, Definitions, Document, InlineNode, LineNumberRestart, LineNumbering, PageMargins,
    PageSize, Paragraph, ParagraphProperties, Run, RunProperties, SectionBoundary, SectionColumns,
    SectionId, Style, StyleId, StyleKind,
};

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).unwrap()
}

fn paragraph_with(id: u64, text: &str, properties: ParagraphProperties) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id: node(id),
        properties: properties.into(),
        inlines: vec![InlineNode::Run(Run {
            id: node(id + 1),
            properties: RunProperties::default().into(),
            text: text.to_owned(),
        })],
    })
}

fn paragraph(id: u64, text: &str) -> BlockNode {
    paragraph_with(id, text, ParagraphProperties::default())
}

fn page_break(id: u64, text: &str) -> BlockNode {
    paragraph_with(
        id,
        text,
        ParagraphProperties {
            page_break_before: Some(true),
            ..ParagraphProperties::default()
        },
    )
}

fn section_break(id: u64, text: &str, section: SectionId) -> BlockNode {
    paragraph_with(
        id,
        text,
        ParagraphProperties {
            section_break: Some(section),
            page_break_before: Some(true),
            ..ParagraphProperties::default()
        },
    )
}

fn section(id: u64, line_numbering: LineNumbering) -> SectionBoundary {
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
        line_numbering,
        watermark: None,
        footnote_props: Default::default(),
        endnote_props: Default::default(),
        text_direction: None,
        bidi: false,
        section_change: None,
    }
}

fn every_line(restart: LineNumberRestart) -> LineNumbering {
    LineNumbering {
        count_by: Some(1),
        start: Some(1),
        distance: None,
        restart: Some(restart),
    }
}

fn document(body: Vec<BlockNode>, sections: Vec<SectionBoundary>) -> Document {
    Document::new(
        node(1),
        body,
        Definitions {
            sections,
            ..Definitions::default()
        },
    )
    .unwrap()
}

fn paginate(document: &Document) -> PaginatedLayout {
    paginate_document(document, &ParleyShaper::new())
}

fn numbers(page: &Page) -> Vec<u32> {
    page.line_numbers.iter().map(|stamp| stamp.number).collect()
}

#[test]
fn a_section_that_declares_line_numbering_stamps_every_line_in_the_margin() {
    let layout = paginate(&document(
        vec![paragraph(100, "First"), paragraph(200, "Second")],
        vec![section(9, every_line(LineNumberRestart::Continuous))],
    ));
    let page = &layout.pages[0];
    assert_eq!(
        numbers(page),
        vec![1, 2],
        "two one-line paragraphs are lines 1 and 2"
    );

    let column_left = page.placed[0].rect.origin.x;
    for (stamp, placed) in page.line_numbers.iter().zip(&page.placed) {
        let advance: i32 = stamp.run.glyphs.iter().map(|g| g.advance.raw()).sum();
        assert!(
            stamp.run.origin.x.raw() < column_left.raw(),
            "line {} is painted inside the text column, not in the margin",
            stamp.number
        );
        assert_eq!(
            stamp.run.origin.x.raw() + advance,
            column_left.raw() - 360,
            "numbers are right-aligned to the auto (0.25in) gap"
        );
        assert!(
            !stamp.run.glyphs.is_empty(),
            "line {} shaped to no glyphs — an invisible number is not a number",
            stamp.number
        );
        let baseline = stamp.run.origin.y.raw();
        assert!(
            baseline >= placed.rect.origin.y.raw()
                && baseline <= placed.rect.origin.y.raw() + placed.rect.size.height.raw(),
            "line {} is stamped outside its paragraph's band",
            stamp.number
        );
    }
}

#[test]
fn a_document_without_line_numbering_stamps_nothing() {
    let layout = paginate(&document(
        vec![paragraph(100, "First"), paragraph(200, "Second")],
        vec![section(9, LineNumbering::default())],
    ));
    assert!(
        layout.pages.iter().all(|page| page.line_numbers.is_empty()),
        "line numbering must be inert unless the section declares it"
    );
}

#[test]
fn the_stamped_numbers_reach_the_paint_list() {
    let layout = paginate(&document(
        vec![paragraph(100, "First")],
        vec![section(9, every_line(LineNumberRestart::Continuous))],
    ));
    let page = &layout.pages[0];
    let stamped = page.line_numbers[0].run.origin;
    let composed = compose_page(page).items.into_iter().any(|item| match item {
        PaintItem::Glyphs { run } => run.origin == stamped && !run.glyphs.is_empty(),
        _ => false,
    });
    assert!(composed, "the line number is not in the display list");
}

#[test]
fn count_by_shows_only_every_nth_line_while_still_counting_the_others() {
    let body = (0..7)
        .map(|i| paragraph(100 + i * 10, "Line"))
        .collect::<Vec<_>>();
    let layout = paginate(&document(
        body,
        vec![section(
            9,
            LineNumbering {
                count_by: Some(3),
                start: Some(1),
                distance: None,
                restart: Some(LineNumberRestart::Continuous),
            },
        )],
    ));
    assert_eq!(
        numbers(&layout.pages[0]),
        vec![3, 6],
        "`countBy=3` labels the 3rd and 6th of seven lines and no others"
    );
}

#[test]
fn start_moves_the_first_lines_number() {
    let layout = paginate(&document(
        vec![paragraph(100, "First"), paragraph(200, "Second")],
        vec![section(
            9,
            LineNumbering {
                count_by: Some(1),
                start: Some(17),
                distance: None,
                restart: Some(LineNumberRestart::Continuous),
            },
        )],
    ));
    assert_eq!(numbers(&layout.pages[0]), vec![17, 18]);
}

#[test]
fn an_explicit_distance_overrides_the_auto_gap() {
    let layout = paginate(&document(
        vec![paragraph(100, "First")],
        vec![section(
            9,
            LineNumbering {
                count_by: Some(1),
                start: Some(1),
                distance: Some(720),
                restart: Some(LineNumberRestart::Continuous),
            },
        )],
    ));
    let page = &layout.pages[0];
    let stamp = &page.line_numbers[0];
    let advance: i32 = stamp.run.glyphs.iter().map(|g| g.advance.raw()).sum();
    assert_eq!(
        stamp.run.origin.x.raw() + advance,
        page.placed[0].rect.origin.x.raw() - 720,
        "a declared `w:distance` must be honoured, not the 0.25in auto default"
    );
}

fn three_page_document(rule: LineNumbering) -> Document {
    document(
        vec![
            paragraph(100, "One"),
            page_break(200, "Two"),
            page_break(300, "Three"),
        ],
        vec![section(9, rule)],
    )
}

#[test]
fn restart_new_page_starts_over_on_every_page() {
    let layout = paginate(&three_page_document(every_line(LineNumberRestart::NewPage)));
    assert_eq!(layout.pages.len(), 3);
    for page in &layout.pages {
        assert_eq!(
            numbers(page),
            vec![1],
            "page {} must restart at the section's start value",
            page.number
        );
    }
}

#[test]
fn restart_continuous_runs_through_the_document() {
    let layout = paginate(&three_page_document(every_line(
        LineNumberRestart::Continuous,
    )));
    assert_eq!(
        layout
            .pages
            .iter()
            .map(numbers)
            .collect::<Vec<_>>()
            .concat(),
        vec![1, 2, 3],
        "a continuous count never restarts"
    );
}

#[test]
fn restart_new_section_starts_over_at_a_section_boundary_but_not_at_a_page_boundary() {
    let layout = paginate(&document(
        vec![
            paragraph(100, "One"),
            page_break(200, "Two"),
            section_break(300, "Three", SectionId::new(node(9))),
            page_break(400, "Four"),
        ],
        vec![
            section(9, every_line(LineNumberRestart::NewSection)),
            section(10, every_line(LineNumberRestart::NewSection)),
        ],
    ));
    let per_page: Vec<Vec<u32>> = layout.pages.iter().map(numbers).collect();
    assert_eq!(
        per_page.concat(),
        vec![1, 2, 3, 1],
        "the count crosses page boundaries inside a section and restarts at the \
         section break, got {per_page:?}"
    );
}

#[test]
fn a_suppressed_paragraph_is_neither_numbered_nor_counted() {
    let suppressed = ParagraphProperties {
        suppress_line_numbers: Some(true),
        ..ParagraphProperties::default()
    };
    let layout = paginate(&document(
        vec![
            paragraph(100, "Numbered one"),
            paragraph_with(200, "Caption", suppressed),
            paragraph(300, "Numbered two"),
        ],
        vec![section(9, every_line(LineNumberRestart::Continuous))],
    ));
    assert_eq!(
        numbers(&layout.pages[0]),
        vec![1, 2],
        "the suppressed paragraph must drop OUT of the count, not just hide its \
         own number — otherwise every line below it is numbered one too high"
    );
    let third = layout.pages[0].placed[2].rect;
    let second_number = layout.pages[0].line_numbers[1].run.origin.y.raw();
    assert!(
        second_number >= third.origin.y.raw()
            && second_number <= third.origin.y.raw() + third.size.height.raw(),
        "line 2 must be stamped beside the third paragraph"
    );
}

#[test]
fn suppress_line_numbers_is_honoured_when_it_comes_from_a_style() {
    let style_id = StyleId::new(node(50));
    let mut styles = misty_office::docs::model::v1::DefinitionMap::default();
    styles.insert(
        style_id,
        Style {
            kind: StyleKind::Paragraph,
            is_default: false,
            name: Some("Caption".to_owned()),
            aliases: None,
            based_on: None,
            next: None,
            link: None,
            hidden: false,
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            q_format: false,
            locked: false,
            paragraph: Some(ParagraphProperties {
                suppress_line_numbers: Some(true),
                ..ParagraphProperties::default()
            }),
            run: None,
            table: None,
            table_row: None,
            table_cell: None,
            conditional: Vec::new(),
            custom_style: false,
        },
    );
    let styled = ParagraphProperties {
        style_ref: Some(style_id),
        ..ParagraphProperties::default()
    };
    let document = Document::new(
        node(1),
        vec![
            paragraph(100, "Numbered one"),
            paragraph_with(200, "Caption", styled),
            paragraph(300, "Numbered two"),
        ],
        Definitions {
            sections: vec![section(9, every_line(LineNumberRestart::Continuous))],
            styles,
            ..Definitions::default()
        },
    )
    .unwrap();
    assert_eq!(
        numbers(&paginate(&document).pages[0]),
        vec![1, 2],
        "a style-level `w:suppressLineNumbers` must reach layout through the cascade"
    );
}

#[test]
fn the_line_number_pass_is_idempotent_across_repeated_paginations() {
    let build = || paginate(&three_page_document(every_line(LineNumberRestart::NewPage)));
    assert_eq!(build(), build());
}
