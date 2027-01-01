use misty_office::docs::layout::block::BlockFragment;
use misty_office::docs::layout::flow::build_galley;
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::layout::text::FieldKind;
use misty_office::docs::layout::units::Twip;
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::{
    BlockNode, Definitions, Document, Field, InlineNode, Paragraph, ParagraphProperties, Run,
    RunProperties, Symbol, Tab, TabAlignment, TabLeader, TabStop,
};

const MEASURE: Twip = Twip(9_360);

const LONG_CAPTION: &str = ": a long descriptive caption that certainly does not fit \
on one single line of an eight and a half inch page with one inch margins on both sides \
of the text column, not even close to fitting";

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).expect("a fresh node id")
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

fn paragraph(id: u64, properties: ParagraphProperties, inlines: Vec<InlineNode>) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id: node(id),
        properties: properties.into(),
        inlines,
    })
}

fn document(body: Vec<BlockNode>) -> Document {
    Document::new(node(1), body, Definitions::default()).expect("a valid document")
}

fn lines(document: &Document) -> Vec<misty_office::docs::layout::text::Line> {
    let shaper = ParleyShaper::new();
    let galley = build_galley(document, &shaper, MEASURE);
    let mut out = Vec::new();
    for fragment in &galley {
        if let BlockFragment::Paragraph { lines, .. } = fragment {
            out.extend(lines.lines.iter().cloned());
        }
    }
    out
}

#[test]
fn a_long_caption_with_a_sequence_field_wraps_instead_of_running_off_the_page() {
    let captioned = document(vec![paragraph(
        100,
        ParagraphProperties::default(),
        vec![
            run(101, "Figure "),
            field(200, " SEQ Figure \\* ARABIC ", "1"),
            run(103, LONG_CAPTION),
        ],
    )]);
    let fielded = lines(&captioned).len();
    assert!(
        fielded > 1,
        "a caption longer than the measure must wrap; it produced {fielded} line(s)"
    );
    let control = document(vec![paragraph(
        100,
        ParagraphProperties::default(),
        vec![run(101, &format!("Figure 1{LONG_CAPTION}"))],
    )]);
    assert_eq!(
        fielded,
        lines(&control).len(),
        "a paragraph with a SEQ field must wrap exactly like the same text without one"
    );
}

#[test]
fn a_cross_reference_in_a_long_sentence_wraps_too() {
    let document = document(vec![paragraph(
        100,
        ParagraphProperties::default(),
        vec![
            run(101, "As set out in "),
            field(200, " REF _Ref12345 \\h ", "Figure 1"),
            run(103, LONG_CAPTION),
        ],
    )]);
    assert!(
        lines(&document).len() > 1,
        "a paragraph containing a REF field must wrap like any other"
    );
}

#[test]
fn a_page_number_field_is_still_a_marker_the_field_pass_can_recompute() {
    let document = document(vec![paragraph(
        100,
        ParagraphProperties::default(),
        vec![run(101, "Page "), field(200, " PAGE ", "1")],
    )]);
    let markers: Vec<FieldKind> = lines(&document)
        .iter()
        .flat_map(|line| line.fields.iter().map(|field| field.kind))
        .collect();
    assert_eq!(
        markers,
        vec![FieldKind::Page],
        "a PAGE field must still reach pagination as a marker"
    );
}

#[test]
fn a_cached_result_that_is_not_plain_text_is_no_longer_dropped() {
    let document = document(vec![paragraph(
        100,
        ParagraphProperties::default(),
        vec![InlineNode::Field(Box::new(Field {
            id: node(200),
            instruction: " REF _Ref1 ".to_owned(),
            kind: misty_office::docs::model::v1::FieldKind::parse(" REF _Ref1 "),
            inlines: vec![InlineNode::Symbol(Box::new(Symbol {
                id: node(201),
                font: "Symbol".to_owned(),
                char: 0x00A7,
                properties: RunProperties::default().into(),
            }))],
            form: None,
            update: Default::default(),
        }))],
    )]);
    let glyphs: usize = lines(&document)
        .iter()
        .flat_map(|line| line.runs.iter())
        .map(|run| run.glyphs.len())
        .sum();
    assert!(
        glyphs > 0,
        "a field whose cached result is a symbol must still paint it"
    );
}

#[test]
fn a_contents_row_with_a_page_reference_draws_its_dot_leader() {
    let properties = ParagraphProperties {
        tabs: vec![TabStop {
            position_twips: MEASURE.raw(),
            alignment: TabAlignment::End,
            leader: Some(TabLeader::Dot),
        }],
        ..ParagraphProperties::default()
    };
    let document = document(vec![paragraph(
        100,
        properties,
        vec![
            run(101, "Typography and character formatting"),
            InlineNode::Tab(Tab { id: node(102) }),
            field(200, " PAGEREF _Toc1 \\h ", "7"),
        ],
    )]);
    let leaders = lines(&document)
        .iter()
        .flat_map(|line| line.runs.iter())
        .filter(|run| run.is_leader)
        .count();
    assert!(
        leaders > 0,
        "a contents row with a dot-leader tab stop must paint leader glyphs"
    );
}

#[test]
fn a_recomputed_field_run_carries_the_faces_metrics_not_zero() {
    let small = RunProperties {
        size_half_points: Some(16),
        ..RunProperties::default()
    };
    let large = RunProperties {
        size_half_points: Some(56),
        ..RunProperties::default()
    };
    let document = document(vec![paragraph(
        100,
        ParagraphProperties::default(),
        vec![
            InlineNode::Run(Run {
                id: node(101),
                properties: large.into(),
                text: "Tall ".to_owned(),
            }),
            InlineNode::Field(Box::new(Field {
                id: node(200),
                instruction: " PAGE ".to_owned(),
                kind: misty_office::docs::model::v1::FieldKind::parse(" PAGE "),
                inlines: vec![InlineNode::Run(Run {
                    id: node(201),
                    properties: small.into(),
                    text: "1".to_owned(),
                })],
                form: None,
                update: Default::default(),
            })),
        ],
    )]);

    let lines = lines(&document);
    let line = lines.first().expect("the paragraph lays out one line");
    let field_run = line
        .runs
        .iter()
        .find(|run| run.size == Twip::from_points(8))
        .expect("the 8pt field value is a run of its own");
    assert!(
        field_run.ascent > Twip::ZERO && field_run.descent > Twip::ZERO,
        "a recomputed field's run must carry its own face metrics, got \
         ascent {:?} descent {:?}",
        field_run.ascent,
        field_run.descent
    );
    assert!(
        field_run.ascent < line.ascent,
        "the 8pt field must report ITS ascent ({:?}), not the 28pt line's ({:?})",
        field_run.ascent,
        line.ascent
    );
}
