use crate::sheets::layout::{Align, DisplayList, GridGeometry, PaintItem, Rect};

fn cell(content: &str, font: &str) -> DisplayList {
    DisplayList {
        items: vec![PaintItem::Text {
            rect: Rect {
                x: 0,
                y: 0,
                w: 3000,
                h: 300,
            },
            content: content.to_owned(),
            align: Align::Left,
            color: None,
            bold: false,
            italic: false,
            font_name: Some(font.to_owned()),
            font_pt: Some(11.0),
        }],
    }
}

#[test]
fn a_flood_of_undrawable_characters_is_counted_not_listed_without_bound() {
    use crate::sheets::render::pdf::{MAX_REPORTED_CHARS, PdfMetadata, PdfPage, write_pdf};
    let flood: String = (0x2_0000u32..0x2_0000 + 70_000)
        .filter_map(char::from_u32)
        .collect();
    let list = cell(&flood, "Calibri");
    let page = PdfPage {
        width: 12240,
        height: 15840,
        margin_left: 1008,
        margin_top: 1080,
        scale: 1.0,
        bands: vec![crate::sheets::render::pdf::PdfBand {
            display_list: &list,
            rows: (0, 0),
            cols: (0, 0),
            origin: (0, 0),
            gridlines: false,
        }],
        header: Default::default(),
        footer: Default::default(),
    };
    let (pdf, report) =
        write_pdf(&[page], &GridGeometry::default(), &PdfMetadata::default()).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    assert_eq!(report.glyphs.undrawn.len(), MAX_REPORTED_CHARS);
    assert_eq!(report.glyphs.undrawn_total, 70_000);
    let wanted: usize = report.glyphs.wanted.values().map(|s| s.len()).sum();
    assert!(wanted <= MAX_REPORTED_CHARS, "{wanted}");
}
