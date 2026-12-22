//! Editing a theme: only the named node changes, in the part and in the package.

use misty_slides_export::color::{ExportError, set_color};
use misty_slides_export::theme::{set_color_map_override, set_scheme_color};
use misty_slides_import::color::Findings;
use misty_slides_import::theme::import_theme;
use misty_slides_model::color::{
    Angle, Color, ColorTransform, ColorValue, Percentage, Rgb, SchemeColor, SystemColor,
    TransformKind as K,
};
use misty_slides_model::theme::{ColorMapOverride, ColorMapSlot, ColorSchemeIndex as I, Theme};
use misty_slides_ooxml::{OoxmlLimits, XmlTree};

const RICH: &str = include_str!("../../misty-slides-import/tests/data/rich-theme.xml");
const A: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"";

fn parse(xml: &str) -> XmlTree {
    XmlTree::parse(xml.as_bytes(), "t", &OoxmlLimits::default()).unwrap()
}

fn text(tree: &XmlTree) -> String {
    String::from_utf8(tree.to_bytes()).unwrap()
}

fn model(tree: &XmlTree) -> Theme {
    import_theme(tree).unwrap().value
}

/// `RICH` with `from` replaced by `to`, where `from` must occur exactly once.
fn rich_with(from: &str, to: &str) -> String {
    assert_eq!(RICH.matches(from).count(), 1, "{from}");
    RICH.replacen(from, to, 1)
}

#[test]
fn editing_a_theme_colour_changes_that_value_and_nothing_else() {
    let mut tree = parse(RICH);
    let changed = set_scheme_color(&mut tree, I::Accent1, &Color::srgb(0x12, 0x34, 0x56)).unwrap();
    assert!(changed);
    assert_eq!(
        text(&tree),
        rich_with(
            r#"<a:accent1><a:srgbClr val="4472C4"/></a:accent1>"#,
            r#"<a:accent1><a:srgbClr val="123456"/></a:accent1>"#,
        )
    );
}

/// Edit, read, write again: the second round moves nothing.
#[test]
fn an_edit_is_stable_once_made() {
    let color = Color {
        value: ColorValue::Hsl {
            hue: Angle(3_600_000),
            sat: Percentage(12_345),
            lum: Percentage(50_000),
        },
        transforms: vec![
            ColorTransform::new(K::LumMod, 75_000),
            ColorTransform::new(K::Comp, 0),
            ColorTransform::new(K::HueOff, -60_000),
        ],
    };
    let mut tree = parse(RICH);
    assert!(set_scheme_color(&mut tree, I::Accent2, &color).unwrap());
    let once = text(&tree);
    let mut again = parse(&once);
    assert_eq!(
        model(&again)
            .elements
            .unwrap()
            .color_scheme
            .unwrap()
            .get(I::Accent2),
        Some(&color)
    );
    assert!(!set_scheme_color(&mut again, I::Accent2, &color).unwrap());
    assert_eq!(text(&again), once);
}

#[test]
fn changing_a_colours_kind_replaces_that_element_only() {
    let mut tree = parse(RICH);
    set_scheme_color(&mut tree, I::Dk1, &Color::srgb(1, 2, 3)).unwrap();
    assert_eq!(
        text(&tree),
        rich_with(
            r#"<a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>"#,
            r#"<a:dk1><a:srgbClr val="010203"/></a:dk1>"#,
        )
    );
}

#[test]
fn every_colour_model_writes_and_reads_back() {
    let values = [
        ColorValue::ScRgb {
            r: Percentage(1),
            g: Percentage(-2),
            b: Percentage(300_000),
        },
        ColorValue::Srgb(Rgb::new(9, 8, 7)),
        ColorValue::Hsl {
            hue: Angle(0),
            sat: Percentage(1),
            lum: Percentage(2),
        },
        ColorValue::System {
            val: SystemColor::ThreeDDkShadow,
            last: Some(Rgb::new(1, 1, 1)),
        },
        ColorValue::System {
            val: SystemColor::MenuBar,
            last: None,
        },
        ColorValue::Scheme(SchemeColor::PhClr),
        ColorValue::Preset(misty_slides_model::color::PresetColor::LtGoldenrodYellow),
    ];
    for from in values {
        for to in values {
            let mut tree = parse(&format!("<a:h {A}><a:srgbClr val=\"000000\"/></a:h>"));
            let root = tree.root();
            set_color(&mut tree, root, &Color::new(from)).unwrap();
            let want = Color::new(to);
            set_color(&mut tree, root, &want).unwrap();
            let mut f = Findings::default();
            let reread = parse(&text(&tree));
            let got = misty_slides_import::color::read_color_choice(&reread, reread.root(), &mut f);
            assert_eq!(got, Some(want), "{from:?} to {to:?}");
            assert_eq!(f, Findings::default());
        }
    }
}

#[test]
fn a_same_kind_edit_patches_attributes_not_the_element() {
    let mut tree = parse(&format!(
        r#"<a:h {A}><a:scrgbClr future="keep" r = '50%' g="1" b="2"/></a:h>"#
    ));
    let root = tree.root();
    let c = Color::new(ColorValue::ScRgb {
        r: Percentage(25_000),
        g: Percentage(1),
        b: Percentage(3),
    });
    assert!(set_color(&mut tree, root, &c).unwrap());
    assert_eq!(
        text(&tree),
        format!(r#"<a:h {A}><a:scrgbClr future="keep" r = '25%' g="1" b="3"/></a:h>"#)
    );
}

#[test]
fn removing_last_colour_removes_only_that_attribute() {
    let mut tree = parse(&format!(
        r#"<a:h {A}><a:sysClr val="window" lastClr="FFFFFF"/></a:h>"#
    ));
    let root = tree.root();
    let c = Color::new(ColorValue::System {
        val: SystemColor::Window,
        last: None,
    });
    assert!(set_color(&mut tree, root, &c).unwrap());
    assert_eq!(
        text(&tree),
        format!(r#"<a:h {A}><a:sysClr val="window"/></a:h>"#)
    );
}

#[test]
fn transform_edits_keep_foreign_children_and_their_place() {
    let mut tree = parse(&format!(
        r#"<a:h {A} xmlns:x="urn:x"><a:srgbClr val="000000"><a:tint val="1"/><x:keep/><a:shade val="2"/></a:srgbClr></a:h>"#
    ));
    let root = tree.root();
    let mut c = Color::srgb(0, 0, 0);
    c.transforms = vec![
        ColorTransform::new(K::Inv, 0),
        ColorTransform::new(K::Alpha, 5),
    ];
    assert!(set_color(&mut tree, root, &c).unwrap());
    let out = text(&tree);
    assert!(
        out.contains(r#"<a:srgbClr val="000000"><a:inv/><a:alpha val="5"/><x:keep/></a:srgbClr>"#),
        "{out}"
    );
    c.transforms.clear();
    assert!(set_color(&mut tree, root, &c).unwrap());
    assert!(text(&tree).contains(r#"<a:srgbClr val="000000"><x:keep/></a:srgbClr>"#));
}

#[test]
fn a_strict_part_gets_strict_percentages() {
    let strict = r#"xmlns:a="http://purl.oclc.org/ooxml/drawingml/main""#;
    let mut tree = parse(&format!("<a:h {strict}><a:srgbClr val=\"000000\"/></a:h>"));
    let root = tree.root();
    let mut c = Color::new(ColorValue::ScRgb {
        r: Percentage(50_000),
        g: Percentage(12_500),
        b: Percentage(-1),
    });
    c.transforms = vec![ColorTransform::new(K::Tint, 40_000)];
    set_color(&mut tree, root, &c).unwrap();
    assert_eq!(
        text(&tree),
        format!(
            r#"<a:h {strict}><a:scrgbClr r="50%" g="12.5%" b="-0.001%"><a:tint val="40%"/></a:scrgbClr></a:h>"#
        )
    );
}

#[test]
fn the_prefix_comes_from_scope() {
    let mut tree = parse(
        r#"<h xmlns="http://schemas.openxmlformats.org/drawingml/2006/main"><srgbClr val="000000"/></h>"#,
    );
    let root = tree.root();
    set_color(
        &mut tree,
        root,
        &Color::new(ColorValue::Scheme(SchemeColor::Tx1)),
    )
    .unwrap();
    assert!(text(&tree).contains(r#"<schemeClr val="tx1"/>"#));

    let mut tree = parse(r#"<h xmlns="urn:other"/>"#);
    let root = tree.root();
    assert_eq!(
        set_color(&mut tree, root, &Color::srgb(0, 0, 0)),
        Err(ExportError::NoNamespace)
    );
}

#[test]
fn colour_map_override_edits() {
    let source = format!("<p:clrMapOvr xmlns:p=\"urn:p\" {A}><a:masterClrMapping/></p:clrMapOvr>");
    let mut tree = parse(&source);
    let root = tree.root();
    assert!(!set_color_map_override(&mut tree, root, &ColorMapOverride::Master).unwrap());
    assert_eq!(text(&tree), source);

    let mut map = misty_slides_model::theme::ColorMap::default();
    map.slots[ColorMapSlot::Bg1 as usize] = Some(I::Dk1);
    let over = ColorMapOverride::Override(map);
    assert!(set_color_map_override(&mut tree, root, &over).unwrap());
    assert!(text(&tree).contains(r#"<a:overrideClrMapping bg1="dk1"/>"#));
    assert!(!set_color_map_override(&mut tree, root, &over).unwrap());
    assert!(set_color_map_override(&mut tree, root, &ColorMapOverride::Master).unwrap());
    assert_eq!(text(&tree), source);

    let mut empty = parse(&format!("<p:clrMapOvr xmlns:p=\"urn:p\" {A}/>"));
    let root = empty.root();
    assert!(set_color_map_override(&mut empty, root, &ColorMapOverride::Master).unwrap());
    assert!(text(&empty).contains("<a:masterClrMapping/></p:clrMapOvr>"));
}

/// A transform the importer dropped, and a value it rounded, are still in the part.
/// Writing the model back keeps both, exactly.
#[test]
fn what_import_set_aside_survives_writing_the_model_back() {
    let source = format!(
        r#"<a:h {A}><a:srgbClr val="000000"><a:tint val="999999"/><a:lumMod val="12.3456%"/></a:srgbClr></a:h>"#
    );
    let mut tree = parse(&source);
    let root = tree.root();
    let mut f = Findings::default();
    let read = misty_slides_import::color::read_color_choice(&tree, root, &mut f).unwrap();
    assert_eq!(read.transforms, [ColorTransform::new(K::LumMod, 12_346)]);
    assert!(!set_color(&mut tree, root, &read).unwrap());
    assert_eq!(text(&tree), source);
}

#[test]
fn a_utf16_part_edits_and_stays_utf16() {
    let mut bytes = vec![0xFF, 0xFE];
    RICH.encode_utf16()
        .for_each(|u| bytes.extend(u.to_le_bytes()));
    let mut tree = XmlTree::parse(&bytes, "t", &OoxmlLimits::default()).unwrap();
    assert_eq!(tree.to_bytes(), bytes);
    set_scheme_color(&mut tree, I::Accent1, &Color::srgb(1, 2, 3)).unwrap();
    let mut want = vec![0xFF, 0xFE];
    rich_with(r#"val="4472C4""#, r#"val="010203""#)
        .encode_utf16()
        .for_each(|u| want.extend(u.to_le_bytes()));
    assert_eq!(tree.to_bytes(), want);
}

#[test]
fn a_malformed_colour_element_is_not_patched() {
    // The walker refuses such a part (`XML-02`), so no parsed tree holds one.
    let source = format!(r#"<a:h {A}><a:srgbClr val="1" val="2"/></a:h>"#);
    let refused = XmlTree::parse(source.as_bytes(), "t", &OoxmlLimits::default());
    assert_eq!(refused.unwrap_err().code(), "SLIDES-XML-0004");
    // One an edit made is still not patched.
    let mut tree = parse(&format!("<a:h {A}/>"));
    let root = tree.root();
    let bad = tree.new_element(r#"a:srgbClr val="1" val="2""#);
    tree.insert_child(root, None, bad);
    let before = text(&tree);
    assert_eq!(
        set_color(&mut tree, root, &Color::srgb(1, 1, 1)),
        Err(ExportError::MalformedNode("colour"))
    );
    assert_eq!(text(&tree), before);
}

/// Mutated parts: an edit either refuses or leaves a part that still parses.
#[test]
fn edits_on_mutated_themes_never_panic_or_corrupt() {
    let mut state: u64 = 0xDEAD_BEEF_CAFE_F00D;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut edited = 0;
    for _ in 0..3000 {
        let mut bytes = RICH.as_bytes().to_vec();
        for _ in 0..(next() % 3 + 1) {
            let at = (next() % bytes.len() as u64) as usize;
            bytes[at] = (next() % 128) as u8;
        }
        let Ok(mut tree) = XmlTree::parse(&bytes, "m", &OoxmlLimits::default()) else {
            continue;
        };
        let before = tree.to_bytes();
        match set_scheme_color(&mut tree, I::Accent1, &Color::srgb(1, 2, 3)) {
            Ok(true) => {
                edited += 1;
                XmlTree::parse(&tree.to_bytes(), "m", &OoxmlLimits::default())
                    .expect("an accepted edit keeps the part parseable");
            }
            Ok(false) => assert_eq!(tree.to_bytes(), before),
            Err(_) => assert_eq!(tree.to_bytes(), before),
        }
    }
    assert!(edited > 100, "{edited}");
}

// --- T1C-01 ---------------------------------------------------------------------------
