//! Tier 1G export: edit a cell's text and fill, save, reopen; only those nodes changed
//! and every other part is byte-identical. Every modelled row is written and removed;
//! decks are a fixed point; edited output validates; hostile models are refused with
//! nothing saved.

use misty_slides_export::slide::patch_slide_part;
use misty_slides_import::color::Findings as ColorFindings;
use misty_slides_import::properties::{Findings, ImportLimits};
use misty_slides_import::slide::{SlideLimits, import_slide_part};
use misty_slides_model::shape::ShapeNode;
use misty_slides_model::slide::{SlideKind, SlidePart};
use misty_slides_model::table::Table;
use misty_slides_ooxml::{OoxmlLimits, XmlTree};

const NS: &str = concat!(
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#
);

fn named_mut<'a>(part: &'a mut SlidePart, name: &str) -> &'a mut ShapeNode {
    let id = part
        .shape_tree()
        .unwrap()
        .descendants()
        .find(|n| n.non_visual.as_ref().and_then(|v| v.name.as_deref()) == Some(name))
        .unwrap_or_else(|| panic!("no {name}"))
        .id;
    part.node_mut(id).unwrap()
}

fn table_mut<'a>(part: &'a mut SlidePart, name: &str) -> &'a mut Table {
    named_mut(part, name).table.as_mut().unwrap()
}

fn read_part(xml: &[u8]) -> SlidePart {
    let tree = XmlTree::parse(xml, "s.xml", &OoxmlLimits::default()).unwrap();
    let limits = ImportLimits::default();
    let mut findings = Findings::new(limits.max_findings);
    let mut color = ColorFindings::default();
    import_slide_part(
        &tree,
        "s.xml",
        &[],
        SlideKind::Slide,
        0,
        &SlideLimits::default(),
        &limits,
        &mut findings,
        &mut color,
    )
    .unwrap()
}

fn patch_between(from: &str, to: &SlidePart) -> Result<Vec<u8>, String> {
    let mut tree = XmlTree::parse(from.as_bytes(), "s.xml", &OoxmlLimits::default()).unwrap();
    patch_slide_part(
        &mut tree,
        "s.xml",
        false,
        &[],
        to,
        &SlideLimits::default(),
        &ImportLimits::default(),
        &OoxmlLimits::default(),
    )
    .map_err(|e| e.code().to_owned())?;
    Ok(tree.to_bytes())
}

#[test]
fn a_table_in_an_alternate_branch_is_refused_as_any_node_is() {
    let table =
        r#"<a:tbl><a:tblGrid><a:gridCol w="1"/></a:tblGrid><a:tr h="1"><a:tc/></a:tr></a:tbl>"#;
    let frame = format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="2" name="t"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="1" cy="1"/></p:xfrm><a:graphic><a:graphicData uri="u">{table}</a:graphicData></a:graphic></p:graphicFrame>"#
    );
    let xml = format!(
        r#"<p:sld {NS} xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><mc:AlternateContent><mc:Fallback>{frame}</mc:Fallback></mc:AlternateContent></p:spTree></p:cSld></p:sld>"#
    );
    let mut wanted = read_part(xml.as_bytes());
    table_mut(&mut wanted, "t").rows[0].cells[0].id = Some("x".to_owned());
    assert_eq!(patch_between(&xml, &wanted).unwrap_err(), "SLIDES-SLE-0002");
}
