//! Tier 1E reading: every element and attribute of the areas, hostile values and limits,
//! and what real decks hold. Edits are tested in `misty-slides-export/tests/drawing.rs`.

use misty_slides_import::drawing::{DrawingFinding as D, DrawingLimits, read_fill};
use misty_slides_import::properties::{
    Elem, Findings, ImportFindingKind as K, ImportLimits, Reader,
};
use misty_slides_model::color::Percentage;
use misty_slides_model::line::LineDash;
use misty_slides_model::properties::Lexical;
use misty_slides_ooxml::{OoxmlLimits, XmlTree};

#[test]
fn one_under_each_limit_is_read() {
    // The limit is the default's own number: one under reads, and the fixtures above go
    // one over. A smaller limit, here, shows the bound is the field and not a constant.
    let xml = br#"<a:gradFill xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:gsLst><a:gs pos="0"><a:srgbClr val="000000"/></a:gs><a:gs pos="1"><a:srgbClr val="000000"/></a:gs></a:gsLst></a:gradFill>"#;
    let tree = XmlTree::parse(xml, "x", &OoxmlLimits::default()).unwrap();
    let import = ImportLimits::default();
    let read = |max: usize| {
        let mut findings = Findings::new(100);
        let mut r = Reader::new(&tree, "x", &import, &mut findings);
        let root = Elem::root(&tree, "x").unwrap();
        let limits = DrawingLimits {
            max_gradient_stops: max,
            ..DrawingLimits::default()
        };
        read_fill(&mut r, &[], limits, &root).unwrap()
    };
    assert!(read(2).is_some());
    assert!(read(1).is_none());
}

#[test]
fn ms_oi29500_departures_are_reported_as_they_are_documented() {
    let dml = "http://schemas.openxmlformats.org/drawingml/2006/main";
    // 2.1.1292: Office wants dash stops above zero. The schema does not, so it is kept.
    let xml =
        format!(r#"<a:ln xmlns:a="{dml}"><a:custDash><a:ds d="0" sp="100"/></a:custDash></a:ln>"#);
    let tree = XmlTree::parse(xml.as_bytes(), "x", &OoxmlLimits::default()).unwrap();
    let import = ImportLimits::default();
    let mut findings = Findings::new(100);
    let mut r = Reader::new(&tree, "x", &import, &mut findings);
    let root = Elem::root(&tree, "x").unwrap();
    let line =
        misty_slides_import::drawing::read_line(&mut r, &[], DrawingLimits::default(), &root)
            .unwrap()
            .unwrap();
    assert!(findings.has(K::Drawing(D::NonPositiveDashStop), "ds"));
    assert_eq!(
        line.dash,
        Some(LineDash::Custom(vec![misty_slides_model::line::DashStop {
            dash: Some(Percentage(0)),
            space: Some(Percentage(100)),
        }]))
    );
    assert_eq!(D::NonPositiveDashStop.code(), "SLIDES-DRW-0002");
    assert_eq!(D::DagWithSiblings.code(), "SLIDES-DRW-0003");
    assert_eq!(D::GeometryRepaired.code(), "SLIDES-DRW-0004");
    assert_eq!(D::EffectReference.code(), "SLIDES-DRW-0005");
    assert_eq!(D::PercentRounded.code(), "SLIDES-DRW-0006");
}
