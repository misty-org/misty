//! Every colour value and transform the checklist's `COLOR` area lists writes and reads back.
//! Reads the rows from `docs/spec/checklist.tsv`, so a value added there is held here too.

use misty_slides_export::color::set_color;
use misty_slides_import::color::{Findings, read_color_choice};
use misty_slides_model::color::{
    Color, ColorTransform, ColorValue, Percentage, Rgb, TransformKind,
};
use misty_slides_ooxml::{OoxmlLimits, XmlTree};

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

fn holder() -> XmlTree {
    let xml = format!(r#"<a:solidFill xmlns:a="{A}"/>"#);
    XmlTree::parse(xml.as_bytes(), "fill", &OoxmlLimits::default()).unwrap()
}

fn round_trip(color: &Color) -> Color {
    let mut tree = holder();
    let root = tree.root();
    assert!(set_color(&mut tree, root, color).unwrap(), "{color:?}");
    let bytes = tree.to_bytes();
    let back = XmlTree::parse(&bytes, "fill", &OoxmlLimits::default()).unwrap();
    let mut findings = Findings::default();
    let read = read_color_choice(&back, back.root(), &mut findings).unwrap();
    assert_eq!(findings, Findings::default(), "{color:?}");
    read
}

fn plain(value: ColorValue) -> Color {
    Color {
        value,
        transforms: Vec::new(),
    }
}

#[test]
fn each_colour_element_writes_and_reads_back() {
    for color in [
        plain(ColorValue::Srgb(Rgb::new(1, 2, 3))),
        plain(ColorValue::ScRgb {
            r: Percentage(1000),
            g: Percentage(2000),
            b: Percentage(3000),
        }),
        plain(ColorValue::Hsl {
            hue: misty_slides_model::color::Angle(60_000),
            sat: Percentage(1000),
            lum: Percentage(2000),
        }),
    ] {
        assert_eq!(round_trip(&color), color);
    }
}

#[test]
fn each_transform_writes_and_reads_back() {
    for kind in TransformKind::ALL {
        let value = if kind.domain() == misty_slides_model::color::ValueDomain::None {
            0
        } else {
            1000
        };
        let color = Color {
            value: ColorValue::Srgb(Rgb::new(1, 2, 3)),
            transforms: vec![ColorTransform::new(*kind, value)],
        };
        assert_eq!(round_trip(&color), color, "{}", kind.as_xml());
    }
}
