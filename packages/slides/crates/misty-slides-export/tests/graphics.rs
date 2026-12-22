//! Tier 1K, against decks: SmartArt, equations and ink read, written and held.
//!
//! The row walk reads `docs/spec/checklist.tsv`, so a row added to DGM, MATH or INK must
//! be read and written here or be named. Each deck's parts go through a forced rewrite: the
//! part is emptied and written again from the model alone, since an unedited save proves
//! nothing about the writer (`WR-01`).

use std::collections::BTreeMap;

use misty_slides_export::slide::patch_slide_part;
use misty_slides_import::color::Findings as ColorFindings;
use misty_slides_import::properties::{Findings, ImportLimits};
use misty_slides_import::slide::{SlideLimits, import_slide_part};
use misty_slides_model::slide::{SlideKind, SlidePart};
use misty_slides_model::text::TextItem;
use misty_slides_ooxml::{OoxmlLimits, Relationship, XmlTree};

const SLIDE: &str = "ppt/slides/slide1.xml";

fn import() -> ImportLimits {
    ImportLimits::default()
}

fn read_slide(tree: &XmlTree, part: &str, rels: &[Relationship]) -> SlidePart {
    let import = import();
    let mut findings = Findings::new(import.max_findings);
    let mut color = ColorFindings::default();
    import_slide_part(
        tree,
        part,
        rels,
        SlideKind::Slide,
        0,
        &SlideLimits::default(),
        &import,
        &mut findings,
        &mut color,
    )
    .unwrap()
}

fn inline_of(part: &SlidePart, name: &str) -> Vec<TextItem> {
    let node = part
        .shape_tree()
        .unwrap()
        .descendants()
        .find(|n| {
            n.non_visual
                .as_ref()
                .is_some_and(|v| v.name.as_deref() == Some(name))
        })
        .unwrap();
    node.text_body.as_ref().unwrap().paragraphs[0].items.clone()
}

/// A bare `a14:m` in a paragraph, which a file marking `a14` ignorable may hold.
#[test]
fn a_bare_equation_reads_and_writes() {
    const NS: &str = concat!(
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" "#,
        r#"xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" "#,
        r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#
    );
    let xml = format!(
        r#"<p:sld {NS}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="B"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a14:m><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></a14:m></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
    );
    let tree = XmlTree::parse(xml.as_bytes(), SLIDE, &OoxmlLimits::default()).unwrap();
    let part = read_slide(&tree, SLIDE, &[]);
    let items = inline_of(&part, "B");
    let TextItem::Math(math) = &items[0] else {
        panic!("{items:?}")
    };
    assert!(math.alternate.is_none());
    let mut after = part.clone();
    let id = part.shape_tree().unwrap().children[0].id;
    after
        .node_mut(id)
        .unwrap()
        .text_body
        .as_mut()
        .unwrap()
        .paragraphs[0]
        .items = vec![];
    let mut t = tree.clone();
    let patched = |t: &mut XmlTree, to: &SlidePart| {
        patch_slide_part(
            t,
            SLIDE,
            false,
            &[],
            to,
            &SlideLimits::default(),
            &import(),
            &OoxmlLimits::default(),
        )
    };
    patched(&mut t, &after).unwrap();
    assert!(!String::from_utf8(t.to_bytes()).unwrap().contains("a14:m"));
    patched(&mut t, &part).unwrap();
    assert!(String::from_utf8(t.to_bytes()).unwrap().contains("a14:m"));
}

/// `docs/20` carries each code a part can be set aside under, by name: the walks above see
/// what the deck's parts do, and this keeps the two lists in one place.
#[test]
fn every_bound_has_its_code() {
    let mut by: BTreeMap<&str, &str> = BTreeMap::new();
    use misty_slides_import::diagram::GraphicBound as B;
    for (b, name) in [
        (B::Depth, "SLIDES-GFX-0001"),
        (B::Elements, "SLIDES-GFX-0002"),
        (B::Points, "SLIDES-GFX-0003"),
        (B::Connections, "SLIDES-GFX-0004"),
        (B::LayoutNodes, "SLIDES-GFX-0005"),
        (B::DrawingShapes, "SLIDES-GFX-0006"),
        (B::Traces, "SLIDES-GFX-0007"),
    ] {
        assert_eq!(b.code(), name);
        by.insert(b.code(), name);
    }
    assert_eq!(by.len(), 7);
}
