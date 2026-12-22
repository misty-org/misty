//! Export of text bodies: edit a run's text and a property, save, reopen; only those nodes
//! changed and every other part is byte-identical. Hostile models are refused with nothing
//! saved.

use misty_slides_export::slide::patch_slide_part;
use misty_slides_import::color::Findings as ColorFindings;
use misty_slides_import::properties::{Findings, ImportLimits};
use misty_slides_import::slide::{SlideLimits, import_slide_part};
use misty_slides_model::fill::Fill;
use misty_slides_model::shape::ShapeNode;
use misty_slides_model::slide::{SlideKind, SlidePart};
use misty_slides_model::text::{TextItem, TextRun, UnderlineLine};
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
