use misty_office::slides::export::slide::patch_slide_part;
use misty_office::slides::import::color::Findings as ColorFindings;
use misty_office::slides::import::properties::{Findings, ImportLimits};
use misty_office::slides::import::slide::{SlideLimits, import_slide_part};
use misty_office::slides::model::color::{ColorValue, Percentage, Rgb};
use misty_office::slides::model::fill::Fill;
use misty_office::slides::model::geometry::{Geometry, PathCommand};
use misty_office::slides::model::line::{Line, LineDash, LineJoin};
use misty_office::slides::model::shape::ShapeNode;
use misty_office::slides::model::slide::{SlideKind, SlidePart};
use misty_office::slides::model::theme::FontCollectionIndex;
use misty_office::slides::ooxml::{OoxmlLimits, XmlTree};

const PART: &str = "ppt/slides/slide1.xml";
const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;

fn spt(props: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld {NS}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="s"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{props}</p:spPr></p:sp></p:spTree></p:cSld></p:sld>"#
    )
}

struct Read {
    tree: XmlTree,
    part: SlidePart,
    findings: Findings,
}

fn read(xml: &str) -> Read {
    let tree = XmlTree::parse(xml.as_bytes(), PART, &OoxmlLimits::default()).unwrap();
    let mut findings = Findings::new(10_000);
    let mut color = ColorFindings::default();
    let part = import_slide_part(
        &tree,
        PART,
        &[],
        SlideKind::Slide,
        0,
        &SlideLimits::default(),
        &ImportLimits::default(),
        &mut findings,
        &mut color,
    )
    .unwrap();
    Read {
        tree,
        part,
        findings,
    }
}

fn patch(tree: &mut XmlTree, after: &SlidePart) -> Result<usize, String> {
    patch_slide_part(
        tree,
        PART,
        false,
        &[],
        after,
        &SlideLimits::default(),
        &ImportLimits::default(),
        &OoxmlLimits::default(),
    )
    .map_err(|e| e.code().to_owned())
}

#[test]
fn unknown_attributes_children_and_extensions_survive_an_edit() {
    let props = r#"<a:prstGeom prst="rect" foo="kept"><a:avLst/></a:prstGeom><a:solidFill bar="kept"><a:srgbClr val="112233" baz="kept"/><x:n xmlns:x="urn:x"/></a:solidFill><a:ln w="1" qux="kept"><x:m xmlns:x="urn:x"/><a:extLst><a:ext uri="{K}"><y:keep xmlns:y="urn:y"/></a:ext></a:extLst></a:ln><a:extLst><a:ext uri="{J}"><y:keep2 xmlns:y="urn:y"/></a:ext></a:extLst>"#;
    let xml = spt(props);
    let r = read(&xml);
    let mut after = r.part.clone();
    let node = after
        .shape_tree_mut()
        .unwrap()
        .children
        .first_mut()
        .unwrap();
    let Some(Fill::Solid(Some(color))) = node.properties.fill.as_mut() else {
        panic!()
    };
    color.value = ColorValue::Srgb(Rgb::new(0xAA, 0xBB, 0xCC));
    node.properties.line.as_mut().unwrap().width = Some(2);
    let mut tree = r.tree.clone();
    patch(&mut tree, &after).unwrap();
    let new = String::from_utf8(tree.to_bytes()).unwrap();
    assert_eq!(
        new,
        xml.replace(r#"val="112233""#, r#"val="AABBCC""#)
            .replace(r#"<a:ln w="1""#, r#"<a:ln w="2""#)
    );
    assert!(
        r.findings.has(
            misty_office::slides::import::properties::ImportFindingKind::RetainedElement,
            "(unknown)"
        ),
        "{:?}",
        r.findings
    );
}

#[test]
fn a_strict_part_writes_percentages_as_percentages() {
    let mut tree = XmlTree::parse(
        spt(r#"<a:ln><a:miter lim="50%"/></a:ln>"#).as_bytes(),
        PART,
        &OoxmlLimits::default(),
    )
    .unwrap();
    let r = read(&String::from_utf8(tree.to_bytes()).unwrap());
    let mut after = r.part.clone();
    let line = after.shape_tree_mut().unwrap().children[0]
        .properties
        .line
        .as_mut()
        .unwrap();
    line.join = Some(LineJoin::Miter(Some(Percentage(25_000))));
    patch(&mut tree, &after).unwrap();
    assert!(
        String::from_utf8(tree.to_bytes())
            .unwrap()
            .contains(r#"lim="25%""#),
        "follows the spelling it replaces"
    );
}

#[test]
fn a_value_the_reader_would_not_believe_is_refused_and_nothing_changes() {
    let xml = spt(r#"<a:ln w="1"/>"#);
    let r = read(&xml);
    let refused = |change: fn(&mut ShapeNode)| {
        let mut after = r.part.clone();
        change(
            after
                .shape_tree_mut()
                .unwrap()
                .children
                .first_mut()
                .unwrap(),
        );
        let mut tree = r.tree.clone();
        patch(&mut tree, &after).unwrap_err()
    };
    let code = refused(|n| n.properties.line.as_mut().unwrap().width = Some(-5));
    assert_eq!(
        code, "SLIDES-EXP-0007",
        "a width below zero does not read back"
    );
    let code = refused(|n| {
        n.properties.line.as_mut().unwrap().width = Some(30_000_000);
    });
    assert_eq!(code, "SLIDES-EXP-0007", "a width over the schema's");
    let code = refused(|n| {
        n.properties.geometry = Some(Geometry::Custom(Box::new(
            misty_office::slides::model::geometry::CustomGeometry {
                guides: Some(vec![misty_office::slides::model::geometry::GeomGuide {
                    name: Some("a\u{1}b".to_owned()),
                    formula: None,
                }]),
                ..Default::default()
            },
        )));
    });
    assert_eq!(code, "SLIDES-EXP-0001", "a character XML cannot carry");
    let code = refused(|n| {
        n.properties.fill = Some(Fill::Blip(Box::new(
            misty_office::slides::model::fill::BlipFill {
                blip: Some(misty_office::slides::model::fill::Blip {
                    embed: Some("rId404".to_owned()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )));
    });
    assert_eq!(
        code, "SLIDES-EXP-0003",
        "a relationship the part does not have"
    );
    let code = refused(|n| {
        n.properties.hidden = Some(Box::new(
            misty_office::slides::model::drawing::HiddenProperties {
                shadow_obscured: Some(true),
                ..Default::default()
            },
        ));
    });
    assert_eq!(
        code, "SLIDES-EXP-0002",
        "an extension with no known uri cannot be added"
    );
}

#[test]
fn a_node_in_alternate_content_is_not_edited_for_its_fill() {
    let xml = format!(
        r#"<p:sld {NS} xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><mc:AlternateContent><mc:Fallback><p:sp><p:nvSpPr><p:cNvPr id="2" name="s"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:noFill/></p:spPr></p:sp></mc:Fallback></mc:AlternateContent></p:spTree></p:cSld></p:sld>"#
    );
    let r = read(&xml);
    let mut after = r.part.clone();
    let node = after
        .shape_tree_mut()
        .unwrap()
        .children
        .first_mut()
        .unwrap();
    assert_eq!(node.properties.fill, Some(Fill::None));
    node.properties.fill = Some(Fill::Group);
    let mut tree = r.tree.clone();
    assert_eq!(patch(&mut tree, &after).unwrap_err(), "SLIDES-SLE-0002");
}

#[test]
fn a_long_path_is_replaced_without_costing_its_square() {
    let cmds = r#"<a:lnTo><a:pt x="1" y="1"/></a:lnTo>"#.repeat(20_000);
    let xml = spt(&format!(
        "<a:custGeom><a:pathLst><a:path>{cmds}</a:path></a:pathLst></a:custGeom>"
    ));
    let r = read(&xml);
    let mut after = r.part.clone();
    let node = after
        .shape_tree_mut()
        .unwrap()
        .children
        .first_mut()
        .unwrap();
    let Some(Geometry::Custom(g)) = node.properties.geometry.as_mut() else {
        panic!()
    };
    g.paths.as_mut().unwrap()[0].commands = vec![PathCommand::Close; 20_000];
    let mut tree = r.tree.clone();
    patch(&mut tree, &after).unwrap();
    let new = String::from_utf8(tree.to_bytes()).unwrap();
    assert_eq!(new.matches("<a:close/>").count(), 20_000);
    assert!(!new.contains("lnTo"));
}

fn body_slide(body: &str, style: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld {NS}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="s"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>{style}<p:txBody>{body}<a:p/></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
    )
}

fn writes(from: &str, to: &str, wanted: &[&str]) -> String {
    let mut tree = read(from).tree;
    let after = read(to).part;
    patch(&mut tree, &after).unwrap_or_else(|e| panic!("{e}: {to}"));
    let out = String::from_utf8(tree.to_bytes()).unwrap();
    assert_eq!(read(&out).part, after, "{out}");
    let mut at = 0;
    for piece in wanted {
        let found = out[at..]
            .find(piece)
            .unwrap_or_else(|| panic!("{piece} not after {at} in {out}"));
        at += found + piece.len();
    }
    out
}

const WARP: &str = r#"<a:prstTxWarp prst="textWave1"><a:avLst><a:gd name="adj1" fmla="val 12500"/><a:gd name="adj2" fmla="val 0"/></a:avLst></a:prstTxWarp>"#;
const SCENE_XML: &str = r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d>"#;
const SP3D_XML: &str = r#"<a:sp3d z="1" extrusionH="2"><a:bevelT w="3" h="4"/></a:sp3d>"#;

#[test]
fn a_bodys_warp_scene_and_3d_are_made_from_nothing_at_their_schema_places() {
    let base = body_slide("<a:bodyPr/>", "");
    let full = body_slide(
        &format!(r#"<a:bodyPr wrap="none">{WARP}<a:noAutofit/>{SCENE_XML}{SP3D_XML}</a:bodyPr>"#),
        "",
    );
    writes(
        &base,
        &full,
        &[
            "prstTxWarp",
            "avLst",
            "adj1",
            "adj2",
            "noAutofit",
            "scene3d",
            "sp3d",
        ],
    );
    let out = writes(&full, &base, &["bodyPr"]);
    assert!(!out.contains("prstTxWarp") && !out.contains("scene3d") && !out.contains("sp3d"));
    let autofit = body_slide(
        r#"<a:bodyPr><a:spAutoFit/><a:extLst><a:ext uri="u"/></a:extLst></a:bodyPr>"#,
        "",
    );
    writes(
        &autofit,
        &body_slide(
            &format!(
                r#"<a:bodyPr>{WARP}<a:spAutoFit/>{SCENE_XML}<a:flatTx z="9"/><a:extLst><a:ext uri="u"/></a:extLst></a:bodyPr>"#
            ),
            "",
        ),
        &["prstTxWarp", "spAutoFit", "scene3d", "flatTx", "extLst"],
    );
}

#[test]
fn a_warp_adjust_edit_changes_that_attribute_and_no_other_byte() {
    let xml = body_slide(&format!("<a:bodyPr>{WARP}</a:bodyPr>"), "");
    let r = read(&xml);
    let mut after = r.part.clone();
    let body = after.shape_tree_mut().unwrap().children[0]
        .text_body
        .as_mut()
        .unwrap();
    body.properties
        .as_mut()
        .unwrap()
        .warp
        .as_mut()
        .unwrap()
        .adjust
        .as_mut()
        .unwrap()[1]
        .formula = Some("val 7".to_owned());
    let mut tree = r.tree;
    patch(&mut tree, &after).unwrap();
    assert_eq!(
        String::from_utf8(tree.to_bytes()).unwrap(),
        xml.replace(r#"name="adj2" fmla="val 0""#, r#"name="adj2" fmla="val 7""#)
    );
    let emptied = body_slide(
        r#"<a:bodyPr><a:prstTxWarp prst="textWave1"><a:avLst/></a:prstTxWarp></a:bodyPr>"#,
        "",
    );
    let out = writes(&xml, &emptied, &["avLst"]);
    assert!(!out.contains("adj1"));
    let bare = body_slide(
        r#"<a:bodyPr><a:prstTxWarp prst="textWave1"/></a:bodyPr>"#,
        "",
    );
    let out = writes(&emptied, &bare, &["prstTxWarp"]);
    assert!(!out.contains("avLst"));
}

#[test]
fn the_text_3d_choice_replaces_itself_and_leaves_no_other() {
    let sp3d = body_slide(&format!("<a:bodyPr>{SP3D_XML}</a:bodyPr>"), "");
    let flat = body_slide(r#"<a:bodyPr><a:flatTx z="5"/></a:bodyPr>"#, "");
    let out = writes(&sp3d, &flat, &["flatTx"]);
    assert!(!out.contains("sp3d"), "{out}");
    let out = writes(&flat, &sp3d, &["sp3d"]);
    assert!(!out.contains("flatTx"), "{out}");
    let both = body_slide(r#"<a:bodyPr><a:sp3d/><a:flatTx z="5"/></a:bodyPr>"#, "");
    assert!(!read(&both).findings.is_empty());
    let out = writes(&both, &flat, &["flatTx"]);
    assert!(!out.contains("sp3d"), "{out}");
}

#[test]
fn choosing_flat_text_replaces_an_extrusion_left_out_over_a_bound() {
    let limits = SlideLimits {
        drawing: misty_office::slides::import::drawing::DrawingLimits {
            max_items_per_property: 1,
            ..Default::default()
        },
        ..SlideLimits::default()
    };
    let xml = body_slide(
        r#"<a:bodyPr><a:sp3d z="1"><a:bevelT/><a:bevelB/></a:sp3d></a:bodyPr>"#,
        "",
    );
    let mut tree = XmlTree::parse(xml.as_bytes(), PART, &OoxmlLimits::default()).unwrap();
    let mut findings = Findings::new(100);
    let mut color = ColorFindings::default();
    let import = ImportLimits::default();
    let mut after = import_slide_part(
        &tree,
        PART,
        &[],
        SlideKind::Slide,
        0,
        &limits,
        &import,
        &mut findings,
        &mut color,
    )
    .unwrap();
    let props = after.shape_tree_mut().unwrap().children[0]
        .text_body
        .as_mut()
        .unwrap()
        .properties
        .as_mut()
        .unwrap();
    assert_eq!(props.text_3d, None, "left out over the bound");
    props.text_3d = Some(misty_office::slides::model::text::Text3D::Flat(
        misty_office::slides::model::d3::FlatText { z: None },
    ));
    patch_slide_part(
        &mut tree,
        PART,
        false,
        &[],
        &after,
        &limits,
        &import,
        &OoxmlLimits::default(),
    )
    .unwrap();
    let out = String::from_utf8(tree.to_bytes()).unwrap();
    assert!(out.contains("flatTx") && !out.contains("sp3d"), "{out}");
}

#[test]
fn a_new_coordinate_past_what_powerpoint_accepts_is_refused_and_nothing_changes() {
    const LIMIT: i64 = 2_147_483_647;
    let bodies: [&str; 14] = [
        r#"<a:sp3d extrusionH="{}"/>"#,
        r#"<a:sp3d contourW="{}"/>"#,
        r#"<a:sp3d><a:bevelT w="{}"/></a:sp3d>"#,
        r#"<a:sp3d><a:bevelB h="{}"/></a:sp3d>"#,
        r#"<a:effectLst><a:blur rad="{}"/></a:effectLst>"#,
        r#"<a:effectLst><a:glow rad="{}"><a:srgbClr val="000000"/></a:glow></a:effectLst>"#,
        r#"<a:effectLst><a:softEdge rad="{}"/></a:effectLst>"#,
        r#"<a:effectLst><a:innerShdw blurRad="{}"><a:srgbClr val="000000"/></a:innerShdw></a:effectLst>"#,
        r#"<a:effectLst><a:outerShdw dist="{}"><a:srgbClr val="000000"/></a:outerShdw></a:effectLst>"#,
        r#"<a:effectLst><a:prstShdw prst="shdw1" dist="{}"><a:srgbClr val="000000"/></a:prstShdw></a:effectLst>"#,
        r#"<a:effectLst><a:reflection blurRad="{}"/></a:effectLst>"#,
        r#"<a:effectLst><a:reflection dist="{}"/></a:effectLst>"#,
        r#"<a:custGeom><a:pathLst><a:path w="{}"/></a:pathLst></a:custGeom>"#,
        r#"<a:custGeom><a:pathLst><a:path h="{}"/></a:pathLst></a:custGeom>"#,
    ];
    for template in bodies {
        let with = |v: i64| spt(&template.replace("{}", &v.to_string()));
        let small = read(&with(1));
        let huge = read(&with(LIMIT + 1));
        let mut tree = small.tree.clone();
        let before = tree.to_bytes();
        assert_eq!(
            patch(&mut tree, &huge.part).unwrap_err(),
            "SLIDES-EXP-0002",
            "{template}"
        );
        let mut fresh = small.tree.clone();
        let exact = read(&with(LIMIT));
        patch(&mut fresh, &exact.part).unwrap_or_else(|e| panic!("{e}: {template}"));
        assert_eq!(
            read(std::str::from_utf8(&fresh.to_bytes()).unwrap()).part,
            exact.part
        );
        assert_ne!(fresh.to_bytes(), before);
        let mut tree = huge.tree.clone();
        let mut after = huge.part.clone();
        after.shape_tree_mut().unwrap().children[0].properties.line = Some(Box::new(Line {
            width: Some(1),
            ..Line::default()
        }));
        patch(&mut tree, &after).unwrap_or_else(|e| panic!("{e}: {template}"));
        let out = String::from_utf8(tree.to_bytes()).unwrap();
        assert!(out.contains(&(LIMIT + 1).to_string()), "{out}");
    }

    let body = |v: i64| {
        body_slide(
            &format!(r#"<a:bodyPr><a:sp3d extrusionH="{v}"/></a:bodyPr>"#),
            "",
        )
    };
    let mut tree = read(&body(1)).tree;
    assert_eq!(
        patch(&mut tree, &read(&body(LIMIT + 1)).part).unwrap_err(),
        "SLIDES-EXP-0002"
    );

    let size = |cx: i64, cy: i64| {
        spt(&format!(
            r#"<a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#
        ))
    };
    let mut tree = read(&size(1, 1)).tree;
    assert_eq!(
        patch(&mut tree, &read(&size(LIMIT + 1, 1)).part).unwrap_err(),
        "SLIDES-EXP-0002"
    );
    let mut tree = read(&size(1, 1)).tree;
    assert_eq!(
        patch(&mut tree, &read(&size(1, LIMIT + 1)).part).unwrap_err(),
        "SLIDES-EXP-0002"
    );
    let mut tree = read(&size(1, 1)).tree;
    patch(&mut tree, &read(&size(LIMIT, LIMIT)).part).unwrap();
    let mut tree = read(&size(LIMIT + 1, 1)).tree;
    patch(&mut tree, &read(&size(LIMIT + 1, 2)).part).unwrap();
    assert!(
        String::from_utf8(tree.to_bytes())
            .unwrap()
            .contains(&(LIMIT + 1).to_string())
    );
}

#[test]
fn a_new_dash_stop_of_zero_or_less_is_refused() {
    let with = |d: i32, sp: i32| {
        spt(&format!(
            r#"<a:ln><a:custDash><a:ds d="{d}" sp="{sp}"/></a:custDash></a:ln>"#
        ))
    };
    for (d, sp) in [(0, 1), (1, 0)] {
        let mut tree = read(&with(1, 1)).tree;
        assert_eq!(
            patch(&mut tree, &read(&with(d, sp)).part).unwrap_err(),
            "SLIDES-EXP-0002",
            "{d} {sp}"
        );
    }
    let r = read(&with(1, 1));
    let mut after = r.part.clone();
    let line = after.shape_tree_mut().unwrap().children[0]
        .properties
        .line
        .as_mut()
        .unwrap();
    let Some(LineDash::Custom(stops)) = line.dash.as_mut() else {
        panic!("no dash")
    };
    stops[0].dash = Some(Percentage(-5));
    let mut tree = r.tree.clone();
    assert_eq!(patch(&mut tree, &after).unwrap_err(), "SLIDES-EXP-0002");
    let mut tree = read(&with(1, 1)).tree;
    patch(&mut tree, &read(&with(2, 3)).part).unwrap();
    let held = read(&with(0, 1));
    let mut tree = held.tree.clone();
    assert_eq!(patch(&mut tree, &held.part), Ok(0));
}

const STYLE_XML: &str = r#"<p:style><a:lnRef idx="1"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="2"><a:schemeClr val="accent2"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent3"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></p:style>"#;

#[test]
fn a_shape_style_is_edited_in_place_and_made_at_its_schema_place() {
    let xml = body_slide("<a:bodyPr/>", STYLE_XML);
    let r = read(&xml);
    assert!(r.findings.is_empty(), "{:?}", r.findings);
    let mut after = r.part.clone();
    let style = after.shape_tree_mut().unwrap().children[0]
        .style
        .as_mut()
        .unwrap();
    style.font.as_mut().unwrap().idx = FontCollectionIndex::from_xml("major");
    style.line.as_mut().unwrap().idx = Some(3);
    let mut tree = r.tree;
    patch(&mut tree, &after).unwrap();
    assert_eq!(
        String::from_utf8(tree.to_bytes()).unwrap(),
        xml.replace(r#"fontRef idx="minor""#, r#"fontRef idx="major""#)
            .replace(r#"lnRef idx="1""#, r#"lnRef idx="3""#)
    );

    let green = xml.replace(
        r#"<a:lnRef idx="1"><a:schemeClr val="accent1"/></a:lnRef>"#,
        r#"<a:lnRef idx="1"><a:srgbClr val="00FF00"/></a:lnRef>"#,
    );
    let out = writes(&xml, &green, &["lnRef", "srgbClr", "fillRef"]);
    assert!(!out.contains(r#"schemeClr val="accent1""#));

    let bare = body_slide("<a:bodyPr/>", "");
    writes(
        &bare,
        &xml,
        &[
            "p:spPr",
            "p:style",
            "lnRef",
            "fillRef",
            "effectRef",
            "fontRef",
            "p:txBody",
        ],
    );
    let out = writes(&xml, &bare, &["p:txBody"]);
    assert!(!out.contains("p:style"));
}

#[test]
fn a_style_short_of_a_reference_or_on_a_group_is_refused() {
    let xml = body_slide("<a:bodyPr/>", STYLE_XML);
    let r = read(&xml);
    let mut after = r.part.clone();
    after.shape_tree_mut().unwrap().children[0]
        .style
        .as_mut()
        .unwrap()
        .effect = None;
    let mut tree = r.tree.clone();
    assert_eq!(patch(&mut tree, &after).unwrap_err(), "SLIDES-EXP-0009");

    let mut after = r.part.clone();
    after.shape_tree_mut().unwrap().style = after.shape_tree().unwrap().children[0].style.clone();
    let mut tree = r.tree.clone();
    assert_eq!(patch(&mut tree, &after).unwrap_err(), "SLIDES-SLE-0001");
}
