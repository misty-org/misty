use misty_office::docs::layout::font_registry::{
    EmbeddedFaceError, register_embedded_fonts, register_embedded_fonts_bounded,
};
use misty_office::docs::layout::fonts::{
    LIBERATION_MONO_BOLD, LIBERATION_MONO_REGULAR, LIBERATION_SANS_REGULAR,
};
use misty_office::docs::layout::model::{ModelPos, ModelRange};
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::layout::text::{
    Decoration, FontId, LineConstraints, LineShaper, StyledRun,
};
use misty_office::docs::layout::units::Twip;
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::{
    BlockNode, Definitions, Document, EmbeddedFace, EmbeddedFontSet, FontDescriptor, FontSig,
    InlineNode, Paragraph, ParagraphProperties, Run, RunProperties,
};
use misty_office::docs::model::v1::{EmbeddedFontProgram, FontProgramFormat, FontProgramStyle};

const FAMILY: &str = "Misty Docs Embedded Probe";
const REGULAR_PART: &str = "word/fonts/font1.odttf";
const BOLD_PART: &str = "word/fonts/font2.odttf";
const KEY: &str = "{3EEE3167-E5B8-4798-AE48-EA6B71E31D4D}";

fn obfuscate(font_key: &str, plain: &[u8]) -> Vec<u8> {
    let digits: Vec<u32> = font_key.chars().filter_map(|c| c.to_digit(16)).collect();
    assert_eq!(digits.len(), 32, "a fontKey is 32 hex digits");
    let key: Vec<u8> = digits
        .chunks(2)
        .map(|pair| (pair[0] * 16 + pair[1]) as u8)
        .rev()
        .collect();
    let mut out = plain.to_vec();
    for (index, byte) in out.iter_mut().take(32).enumerate() {
        *byte ^= key[index % 16];
    }
    out
}

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).unwrap()
}

fn face(part_name: &str) -> Option<EmbeddedFace> {
    Some(EmbeddedFace {
        font_key: KEY.to_owned(),
        subsetted: false,
        relationship_id: "rId1".to_owned(),
        part_name: part_name.to_owned(),
    })
}

fn document(embedded: EmbeddedFontSet) -> Document {
    Document::new(
        node(1),
        vec![BlockNode::Paragraph(Paragraph {
            id: node(10),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::Run(Run {
                id: node(11),
                properties: RunProperties::default().into(),
                text: "iiiWWW".to_owned(),
            })],
        })],
        Definitions {
            font_table: vec![FontDescriptor {
                name: FAMILY.to_owned(),
                alt_name: None,
                panose1: None,
                charset: None,
                family: None,
                pitch: None,
                sig: FontSig::default(),
                not_true_type: false,
                embedded,
            }],
            ..Definitions::default()
        },
    )
    .expect("the probe document is valid")
}

fn regular_only() -> EmbeddedFontSet {
    EmbeddedFontSet {
        regular: face(REGULAR_PART),
        ..EmbeddedFontSet::default()
    }
}

fn styled(bold: bool, italic: bool) -> StyledRun<'static> {
    StyledRun {
        text: "iiiWWW".into(),
        requested_family: Some(FAMILY.into()),
        requested_family_kind: None,
        font: FontId(0),
        size: Twip::from_points(11),
        character_scale_percent: 100,
        bold,
        italic,
        letter_spacing: Twip::ZERO,
        color: [0, 0, 0, 255],
        decoration: Decoration::default(),
        highlight: None,
        shading: None,
        baseline_shift: Twip::ZERO,
    }
}

fn shape(shaper: &ParleyShaper, bold: bool, italic: bool) -> (FontId, Vec<i32>) {
    let anchor = node(10);
    let layout = shaper.shape_paragraph(
        &[styled(bold, italic)],
        LineConstraints {
            max_width: Twip::from_points(400),
            ..LineConstraints::default()
        },
        ModelRange::new(ModelPos::new(anchor, 0), ModelPos::new(anchor, 6)),
    );
    let run = layout.lines[0].runs.first().expect("the run shaped");
    (
        run.font,
        run.glyphs.iter().map(|glyph| glyph.advance.raw()).collect(),
    )
}

#[test]
fn a_missing_odttf_part_is_reported() {
    let doc = document(regular_only());
    let shaper = ParleyShaper::new();
    let outcome = register_embedded_fonts(&shaper, &doc, |_| None);
    assert_eq!(outcome.faces, 0);
    assert_eq!(outcome.failures.len(), 1);
    assert_eq!(outcome.failures[0].error, EmbeddedFaceError::MissingPart);
    assert_eq!(
        outcome.failures[0].error.as_str(),
        "missing-part",
        "the reason reaches the host as a stable report id",
    );
}

#[test]
fn a_malformed_font_key_is_reported() {
    let mut embedded = regular_only();
    embedded.regular.as_mut().unwrap().font_key = "{not-a-guid}".to_owned();
    let doc = document(embedded);
    let odttf = obfuscate(KEY, LIBERATION_MONO_REGULAR);

    let shaper = ParleyShaper::new();
    let outcome = register_embedded_fonts(&shaper, &doc, |_| Some(odttf.as_slice()));
    assert_eq!(outcome.faces, 0);
    assert_eq!(
        outcome.failures[0].error,
        EmbeddedFaceError::MalformedFontKey,
    );
}

#[test]
fn the_aggregate_font_budget_refuses_further_faces() {
    let doc = document(EmbeddedFontSet {
        regular: face(REGULAR_PART),
        bold: face(BOLD_PART),
        ..EmbeddedFontSet::default()
    });
    let first = obfuscate(KEY, LIBERATION_MONO_REGULAR);
    let second = obfuscate(KEY, LIBERATION_SANS_REGULAR);
    let budget = first.len() as u64 + 16;

    let shaper = ParleyShaper::new();
    let outcome = register_embedded_fonts_bounded(
        &shaper,
        &doc,
        |part| {
            if part == REGULAR_PART {
                Some(first.as_slice())
            } else {
                Some(second.as_slice())
            }
        },
        budget,
    );
    assert_eq!(outcome.faces, 1, "only the first face fit the budget");
    assert_eq!(outcome.failures.len(), 1);
    assert_eq!(outcome.failures[0].error, EmbeddedFaceError::BudgetExceeded,);
    assert_eq!(outcome.failures[0].slot, "w:embedBold");
}

#[test]
fn a_document_without_embedded_fonts_is_unaffected() {
    let doc = document(EmbeddedFontSet::default());
    let shaper = ParleyShaper::new();
    let outcome = register_embedded_fonts(&shaper, &doc, |_| {
        panic!("no part should be requested when nothing is embedded")
    });
    assert_eq!(outcome, Default::default());
    assert!(shaper.registry().snapshot().is_empty());
}

const PROGRAM_REGULAR: &str = "pdf/fonts/F1.ttf";
const PROGRAM_BOLD: &str = "pdf/fonts/F2.ttf";

fn program_document(programs: Vec<EmbeddedFontProgram>) -> Document {
    Document::new(
        node(1),
        vec![BlockNode::Paragraph(Paragraph {
            id: node(10),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::Run(Run {
                id: node(11),
                properties: RunProperties::default().into(),
                text: "iiiWWW".to_owned(),
            })],
        })],
        Definitions {
            font_programs: programs,
            ..Definitions::default()
        },
    )
    .expect("the probe document is valid")
}

fn program(style: FontProgramStyle, format: FontProgramFormat, part: &str) -> EmbeddedFontProgram {
    EmbeddedFontProgram::new(FAMILY, style, format, part).with_subsetted(true)
}

#[test]
fn a_bold_font_program_serves_bold_runs() {
    let doc = program_document(vec![
        program(
            FontProgramStyle::Bold,
            FontProgramFormat::TrueType,
            PROGRAM_BOLD,
        ),
        program(
            FontProgramStyle::Regular,
            FontProgramFormat::TrueType,
            PROGRAM_REGULAR,
        ),
    ]);
    let shaper = ParleyShaper::new();
    let outcome = register_embedded_fonts(&shaper, &doc, |part| match part {
        PROGRAM_REGULAR => Some(LIBERATION_MONO_BOLD),
        PROGRAM_BOLD => Some(LIBERATION_MONO_REGULAR),
        _ => None,
    });
    assert_eq!(outcome.faces, 2, "{:?}", outcome.failures);
    for (bold, expected) in [
        (false, LIBERATION_MONO_BOLD),
        (true, LIBERATION_MONO_REGULAR),
    ] {
        let (id, _) = shape(&shaper, bold, false);
        assert!(
            shaper.registry().face(id).unwrap().bytes.as_slice() == expected,
            "bold={bold} picked the program its style declares"
        );
    }
}

#[test]
fn a_program_with_contradicting_or_missing_bytes_is_reported() {
    let doc = program_document(vec![
        program(
            FontProgramStyle::Regular,
            FontProgramFormat::OpenTypeCff,
            PROGRAM_REGULAR,
        ),
        program(
            FontProgramStyle::Bold,
            FontProgramFormat::TrueType,
            PROGRAM_BOLD,
        ),
    ]);
    let shaper = ParleyShaper::new();
    let outcome = register_embedded_fonts(&shaper, &doc, |part| {
        (part == PROGRAM_REGULAR).then_some(LIBERATION_MONO_REGULAR)
    });
    assert_eq!(outcome.faces, 0);
    let errors: Vec<_> = outcome.failures.iter().map(|f| f.error).collect();
    assert_eq!(
        errors,
        vec![EmbeddedFaceError::NotSfnt, EmbeddedFaceError::MissingPart]
    );
}
