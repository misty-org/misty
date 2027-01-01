use misty_office::docs::layout::block::BlockFragment;
use misty_office::docs::layout::document_layout::paginate_document;
use misty_office::docs::layout::page::PaginatedLayout;
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::ColumnDef;
use misty_office::docs::model::v1::{
    BlockNode, Definitions, Document, InlineNode, PageMargins, PageSize, Paragraph,
    ParagraphProperties, Run, RunProperties, SectionBoundary, SectionColumns, SectionId,
};

const HEADING: u64 = 9_000;
const BODY: u64 = 9_010;

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).unwrap()
}

fn paragraph(id: u64, text: &str, properties: ParagraphProperties) -> BlockNode {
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

fn section() -> SectionBoundary {
    SectionBoundary {
        id: SectionId::new(node(1)),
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

fn document(fillers: u64, with_section: bool) -> Document {
    let mut body: Vec<BlockNode> = (0..fillers)
        .map(|i| paragraph(10 + i * 2, "Filler line.", ParagraphProperties::default()))
        .collect();
    body.push(paragraph(
        HEADING,
        "Invoicing and Payment",
        ParagraphProperties {
            keep_next: Some(true),
            ..ParagraphProperties::default()
        },
    ));
    body.push(paragraph(
        BODY,
        &"Contractor will submit invoices in accordance with the schedule. ".repeat(24),
        ParagraphProperties {
            widow_control: Some(true),
            ..ParagraphProperties::default()
        },
    ));
    let mut definitions = Definitions::default();
    if with_section {
        definitions.sections.push(section());
    }
    Document::new(node(2), body, definitions).expect("valid document")
}

fn placements(layout: &PaginatedLayout, id: u64) -> Vec<(usize, &BlockFragment, i32)> {
    let mut out = Vec::new();
    for (index, page) in layout.pages.iter().enumerate() {
        for placed in &page.placed {
            if placed.fragment.node_id() == node(id) {
                out.push((index, &placed.fragment, placed.rect.origin.y.raw()));
            }
        }
    }
    out
}

fn line_heights(fragment: &BlockFragment) -> Vec<i32> {
    match fragment {
        BlockFragment::Paragraph { lines, .. } => {
            lines.lines.iter().map(|line| line.height.raw()).collect()
        }
        BlockFragment::TableRow { .. } => Vec::new(),
    }
}

fn check(with_section: bool) {
    let shaper = ParleyShaper::new();
    let mut heading_kept_at_a_page_foot = false;
    for fillers in 20..60 {
        let layout = paginate_document(&document(fillers, with_section), &shaper);
        let heading = placements(&layout, HEADING);
        let body = placements(&layout, BODY);
        assert_eq!(heading.len(), 1, "{fillers}: one heading");
        let (heading_page, heading_fragment, heading_top) = heading[0];
        assert_eq!(
            body[0].0, heading_page,
            "{fillers}: the heading is on the page where its paragraph starts"
        );
        let heading_height = heading_fragment.height().raw();
        let body_lines = line_heights(body[0].1);
        if heading_page > 0 && heading_top == layout.pages[heading_page].content_area.origin.y.raw()
        {
            let previous = &layout.pages[heading_page - 1];
            let used = previous
                .placed
                .iter()
                .map(|placed| placed.rect.origin.y.raw() + placed.rect.size.height.raw())
                .max()
                .unwrap_or(0);
            let room = previous.content_area.origin.y.raw()
                + previous.content_area.size.height.raw()
                - used;
            let needed = heading_height + body_lines.iter().take(2).sum::<i32>();
            assert!(
                room < needed,
                "{fillers} fillers (section: {with_section}): the heading moved to page {} \
                 although page {} had {room} twips left and it needed only {needed}",
                heading_page + 1,
                heading_page
            );
        }
        if body.len() > 1 && body[0].0 == heading_page {
            heading_kept_at_a_page_foot = true;
        }
    }
    assert!(
        heading_kept_at_a_page_foot,
        "precondition: some filler length puts the heading near a page foot, \
         with its paragraph split onto the next page"
    );
}

#[test]
fn keep_with_next_keeps_the_heading_with_the_first_lines_of_its_paragraph() {
    check(false);
}

#[test]
fn keep_with_next_keeps_the_heading_with_the_first_lines_in_a_sectioned_document() {
    check(true);
}

fn unequal_columns() -> SectionColumns {
    SectionColumns {
        count: 2,
        space_twips: None,
        separator: None,
        equal_width: Some(false),
        columns: vec![
            ColumnDef {
                width_twips: 3_163,
                space_twips: Some(720),
            },
            ColumnDef {
                width_twips: 5_477,
                space_twips: None,
            },
        ],
    }
}

fn unequal_column_document(fillers: u64) -> Document {
    let mut body: Vec<BlockNode> = (0..fillers)
        .map(|i| paragraph(10 + i * 2, "Filler.", ParagraphProperties::default()))
        .collect();
    body.push(paragraph(
        HEADING,
        "Terms",
        ParagraphProperties {
            keep_next: Some(true),
            ..ParagraphProperties::default()
        },
    ));
    body.push(paragraph(
        BODY,
        &"Payment is due within thirty days of the invoice. ".repeat(8),
        ParagraphProperties::default(),
    ));
    let mut definitions = Definitions::default();
    let mut section = section();
    section.columns = unequal_columns();
    definitions.sections.push(section);
    Document::new(node(2), body, definitions).expect("valid document")
}

fn first_column_of(layout: &PaginatedLayout, id: u64) -> (usize, i32) {
    layout
        .pages
        .iter()
        .enumerate()
        .find_map(|(index, page)| {
            page.placed
                .iter()
                .find(|placed| placed.fragment.node_id() == node(id))
                .map(|placed| (index, placed.rect.origin.x.raw()))
        })
        .expect("the fragment is placed")
}

#[test]
fn keep_with_next_keeps_the_heading_in_its_paragraphs_column_across_unequal_columns() {
    let shaper = ParleyShaper::new();
    let mut group_moved_together = false;
    for fillers in 20..44 {
        let layout = paginate_document(&unequal_column_document(fillers), &shaper);
        let heading = first_column_of(&layout, HEADING);
        let body = first_column_of(&layout, BODY);
        assert_eq!(
            heading, body,
            "{fillers} fillers: the heading (page {}, x {}) is not in the column where \
             its paragraph starts (page {}, x {})",
            heading.0, heading.1, body.0, body.1
        );
        let pieces = placements(&layout, BODY).len();
        assert_eq!(
            pieces, 1,
            "{fillers} fillers: the paragraph is split into {pieces} pieces across \
             columns of different widths, though the wide column holds it whole"
        );
        let first_filler = first_column_of(&layout, 10);
        if heading.0 == first_filler.0 && heading.1 != first_filler.1 {
            group_moved_together = true;
        }
    }
    assert!(
        group_moved_together,
        "precondition: some filler length leaves too little of the narrow column for \
         the paragraph, so the heading and paragraph move to the wide column"
    );
}
