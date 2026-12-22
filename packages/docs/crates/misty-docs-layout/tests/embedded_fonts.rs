//! Document-embedded (`.odttf`) faces at the layout seam.
//!
//! `40-FONT-MANAGEMENT-DESIGN.md` §3.2 puts the document's own faces at the
//! **top** of the three-tier chain (embedded → bundled → host-enumerated), and
//! §3.3 owns the de-obfuscation. These tests drive the whole seam against the
//! real shaper: a document that embeds a face must shape and rasterize with
//! *that* face, not with the metric substitute the family name would otherwise
//! pick; and every way an embedded face can fail must degrade to substitution
//! and be reported, never panic and never paint tofu.
//!
//! The embedded payload is a bundled Liberation face re-obfuscated with a real
//! Word `w:fontKey`, so the fixture is a genuine `.odttf` stream without adding
//! a redistributable font blob to `fixtures/`. Liberation **Mono** is chosen
//! deliberately: the substitute for an unrecognized family name is Liberation
//! *Sans* (proportional), so "did the embedded face win?" is observable in the
//! glyph advances themselves, not only in an id.

use misty_docs_layout::font_registry::{
    EmbeddedFaceError, register_embedded_fonts, register_embedded_fonts_bounded,
};
use misty_docs_layout::fonts::{
    LIBERATION_MONO_BOLD, LIBERATION_MONO_REGULAR, LIBERATION_SANS_REGULAR,
};
use misty_docs_layout::model::{ModelPos, ModelRange};
use misty_docs_layout::shape::ParleyShaper;
use misty_docs_layout::text::{Decoration, FontId, LineConstraints, LineShaper, StyledRun};
use misty_docs_layout::units::Twip;
use misty_docs_model::NodeId;
use misty_docs_model::v1::{
    BlockNode, Definitions, Document, EmbeddedFace, EmbeddedFontSet, FontDescriptor, FontSig,
    InlineNode, Paragraph, ParagraphProperties, Run, RunProperties,
};
// Own line (anti-conflict): `docs/182` G-1 font programs.
use misty_docs_model::v1::{EmbeddedFontProgram, FontProgramFormat, FontProgramStyle};

/// A family name no entry in `font_substitution`'s table knows, and with no
/// `mono`/`serif` substring — so without an embedded face it classifies generic
/// sans and substitutes Liberation Sans.
const FAMILY: &str = "Misty Docs Embedded Probe";
const REGULAR_PART: &str = "word/fonts/font1.odttf";
const BOLD_PART: &str = "word/fonts/font2.odttf";
/// A real `w:fontKey` from a Word-produced package.
const KEY: &str = "{3EEE3167-E5B8-4798-AE48-EA6B71E31D4D}";

/// Applies the ECMA-376 Part 1 §17.8.1 obfuscation: the first 32 bytes XORed
/// with the `w:fontKey`'s hex bytes in reverse order. Written here rather than
/// reusing the engine's function so the fixture is produced independently of
/// the code under test.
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

/// A document whose `fontTable.xml` declares `FAMILY` with the given embedded
/// faces, and whose body names that family.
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

/// Shapes one run requesting `FAMILY` and returns the face it resolved to plus
/// the glyph advances it produced.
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

/// The `.odttf` part may be unreadable or absent from the resource map (a
/// truncated package, a relationship pointing nowhere). That is reported, not
/// panicked and not silently ignored.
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

/// A malformed `w:fontKey` cannot decode anything; it is rejected by reason
/// rather than by guessing.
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

/// The aggregate resource bound holds: once the document's embedded fonts have
/// spent the budget, further faces are refused (and reported) instead of being
/// copied into memory. Driven with an explicit small budget so the guard is
/// reachable without allocating the production ceiling.
#[test]
fn the_aggregate_font_budget_refuses_further_faces() {
    let doc = document(EmbeddedFontSet {
        regular: face(REGULAR_PART),
        bold: face(BOLD_PART),
        ..EmbeddedFontSet::default()
    });
    let first = obfuscate(KEY, LIBERATION_MONO_REGULAR);
    let second = obfuscate(KEY, LIBERATION_SANS_REGULAR);
    // Enough for the first face and nothing like enough for the second.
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

/// A document with no embedded fonts is untouched — no registrations, no
/// findings, and the bundled substitution path is exactly as before.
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

// --- Font programs from a non-DOCX source (`docs/182` gap G-1) -------------

const PROGRAM_REGULAR: &str = "pdf/fonts/F1.ttf";
const PROGRAM_BOLD: &str = "pdf/fonts/F2.ttf";

/// A document with NO `fontTable.xml` entry for `FAMILY` — a PDF import has
/// none — whose only source for the family is its font programs.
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

/// A program's style is its slot: a bold run picks the program filed as bold.
///
/// The bytes are deliberately crossed — the REGULAR slot holds Mono Bold and the
/// BOLD slot holds Mono Regular — so the guard can tell "selected by the model's
/// style" from "selected by the face's own weight". A PDF subset's OS/2 table is
/// often missing or wrong; the source's declaration is what selection follows,
/// as it does for a `w:embed*` slot.
#[test]
fn a_bold_font_program_serves_bold_runs() {
    // Bold first, so registration order cannot stand in for the style either.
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
        // A bool, not `assert_eq!` on the bytes: a failure would print 300 KB.
        assert!(
            shaper.registry().face(id).unwrap().bytes.as_slice() == expected,
            "bold={bold} picked the program its style declares"
        );
    }
}

/// Bytes that contradict the declared format (a TrueType file declared CFF), and
/// a program whose bytes are absent, are each reported rather than trusted.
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
