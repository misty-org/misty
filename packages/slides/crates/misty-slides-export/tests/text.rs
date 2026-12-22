//! Tier 1F export: edit a run's text and a property, save, reopen; only those nodes
//! changed and every other part is byte-identical. Every row and enum value of TEXT is
//! written; real decks are a fixed point; edited output validates; hostile models are
//! refused with nothing saved.

use misty_slides_export::slide::patch_slide_part;
use misty_slides_import::color::Findings as ColorFindings;
use misty_slides_import::properties::{Findings, ImportLimits};
use misty_slides_import::slide::{SlideLimits, import_slide_part};
use misty_slides_model::fill::Fill;
use misty_slides_model::line::Line;
use misty_slides_model::shape::ShapeNode;
use misty_slides_model::slide::{SlideKind, SlidePart};
use misty_slides_model::text::{TextRun, UnderlineLine};
use misty_slides_ooxml::{OoxmlLimits, Relationship, TargetMode, XmlTree};

include!("../../misty-slides-import/tests/text_tables.inc");

fn body_rels() -> Vec<Relationship> {
    let make = |id: &str, kind: &str, target: &str, mode| Relationship {
        id: id.to_owned(),
        rel_type: format!("{NS_R}/{kind}"),
        target: target.to_owned(),
        mode,
    };
    vec![
        make(
            "rId2",
            "hyperlink",
            "https://example.invalid/",
            TargetMode::External,
        ),
        make("rId3", "image", "../media/image1.png", TargetMode::Internal),
    ]
}

fn read_part(xml: &[u8]) -> SlidePart {
    let tree = XmlTree::parse(xml, "s.xml", &OoxmlLimits::default()).unwrap();
    let limits = ImportLimits::default();
    let mut findings = Findings::new(limits.max_findings);
    let mut color = ColorFindings::default();
    import_slide_part(
        &tree,
        "s.xml",
        &body_rels(),
        SlideKind::Slide,
        0,
        &SlideLimits::default(),
        &limits,
        &mut findings,
        &mut color,
    )
    .unwrap()
}

/// Patch a slide holding `from` to the model of `to`, returning the bytes or the code.
fn patch_between(from: &str, to: &SlidePart) -> Result<Vec<u8>, String> {
    let xml = slide_with_body(from);
    let mut tree = XmlTree::parse(xml.as_bytes(), "s.xml", &OoxmlLimits::default()).unwrap();
    patch_slide_part(
        &mut tree,
        "s.xml",
        false,
        &body_rels(),
        to,
        &SlideLimits::default(),
        &ImportLimits::default(),
        &OoxmlLimits::default(),
    )
    .map_err(|e| e.code().to_owned())?;
    Ok(tree.to_bytes())
}

#[test]
fn every_row_of_the_text_area_is_written_or_refused_or_left_alone() {
    let mut written = 0;
    for id in property_rows() {
        let Some(row) = text_row(&id) else { continue };
        let base = read_part(slide_with_body(&row.base).as_bytes());
        let with = read_part(slide_with_body(&row.with).as_bytes());

        // Adding it: the patch reads back as asked, by `patch_slide_part`'s own check
        // and again here, in a second place.
        match (row.outcome, patch_between(&row.base, &with)) {
            (Outcome::Modelled, Ok(bytes)) => {
                assert_eq!(read_part(&bytes), with, "{id}");
                written += 1;
            }
            (Outcome::Reported, Ok(bytes)) => {
                assert_eq!(
                    bytes,
                    slide_with_body(&row.base).into_bytes(),
                    "{id}: nothing in the model, so nothing to write"
                );
            }
            (outcome, other) => panic!("{id}: {outcome:?} gave {other:?}"),
        }

        // Taking it away: back to the base, or refused where the schema requires it.
        let required = matches!(
            id.as_str(),
            "CT_TextBody/bodyPr" | "CT_TextBody/p" | "CT_RegularTextRun/t" | "CT_TextField/@id"
        );
        match patch_between(&row.with, &base) {
            Ok(bytes) => {
                assert!(!required, "{id}: required, and removed");
                assert_eq!(read_part(&bytes), base, "{id}");
            }
            Err(code) => {
                assert!(required, "{id}: refused with {code}");
                assert_eq!(code, "SLIDES-EXP-0009", "{id}");
            }
        }
    }
    assert!(written >= 110, "{written} rows written");
}

/// `uLn` is `a:CT_LineProperties` under another name, so a new child goes in at the same
/// schema position: before an `extLst` that only the tree holds, and not after it.
#[test]
fn a_new_child_of_an_underline_line_goes_before_its_extension() {
    let from = concat!(
        r#"<a:bodyPr/><a:p><a:r><a:rPr><a:uLn w="1"><a:extLst><a:ext uri="{00000000-0000-0000-0000-000000000009}"/></a:extLst></a:uLn></a:rPr>"#,
        r#"<a:t>x</a:t></a:r></a:p>"#
    );
    let mut wanted = read_part(slide_with_body(from).as_bytes());
    let run = first_run_of_mut(&mut wanted.shape_tree_mut().unwrap().children[0]);
    let properties = run.properties.as_mut().unwrap();
    let Some(UnderlineLine::Line(line)) = properties.underline_line.as_mut() else {
        panic!("no uLn");
    };
    line.fill = Some(Fill::None);
    let bytes = patch_between(from, &wanted).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    let fill = text.find("<a:noFill").unwrap();
    let extension = text.find("<a:extLst").unwrap();
    assert!(fill < extension, "{text}");
    assert_eq!(read_part(&bytes), wanted);
}

#[test]
fn every_enum_value_in_the_text_rows_is_written_and_reads_back() {
    let rows = enum_rows();
    assert!(rows.len() >= 100);
    let mut by_type: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (t, v) in &rows {
        by_type.entry(t).or_default().push(v);
    }
    for (simple_type, values) in by_type {
        let case = enum_case(simple_type);
        for (at, value) in values.iter().enumerate() {
            let other = values[(at + 1) % values.len()];
            let xml = (case.xml)(other);
            let mut wanted = read_part(slide_with_body(&xml).as_bytes());
            let shape = &mut wanted.shape_tree_mut().unwrap().children[0];
            (case.set)(shape.text_body.as_mut().unwrap(), value);
            let bytes = patch_between(&xml, &wanted).unwrap_or_else(|c| panic!("{value}: {c}"));
            let read = read_part(&bytes);
            let body = read.shape_tree().unwrap().children[0].text_body.as_ref();
            assert_eq!(
                (case.get)(body.unwrap()).as_deref(),
                Some(*value),
                "{simple_type}"
            );
            let text = String::from_utf8(bytes).unwrap();
            let lexeme = format!(r#"="{value}""#);
            assert!(text.contains(&lexeme), "{simple_type}: {value} not spelled");
        }
    }
}

fn first_run_of_mut(shape: &mut ShapeNode) -> &mut TextRun {
    let body = shape.text_body.as_mut().unwrap();
    body.paragraphs
        .iter_mut()
        .flat_map(|p| p.items.iter_mut())
        .find_map(|i| match i {
            TextItem::Run(r) => Some(r),
            _ => None,
        })
        .unwrap()
}
