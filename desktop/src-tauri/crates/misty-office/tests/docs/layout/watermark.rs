use misty_office::docs::layout::compose::compose_page;
use misty_office::docs::layout::display::{LayerBlend, PaintItem};
use misty_office::docs::layout::document_layout::paginate_document;
use misty_office::docs::layout::page::PlacedWatermarkContent;
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::WatermarkBox;
use misty_office::docs::model::v1::{
    BlockNode, Definitions, Document, InlineNode, PageMargins, PageSize, Paragraph,
    ParagraphProperties, Rgba, Run, RunProperties, SectionBoundary, SectionColumns, SectionId,
    Watermark, WatermarkContent, WatermarkLayout, WatermarkText,
};

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).unwrap()
}

fn paragraph(id: u64, text: &str, break_before: bool) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id: node(id),
        properties: ParagraphProperties {
            page_break_before: Some(break_before),
            ..ParagraphProperties::default()
        }
        .into(),
        inlines: vec![InlineNode::Run(Run {
            id: node(id + 1),
            properties: RunProperties::default().into(),
            text: text.to_owned(),
        })],
    })
}

fn section(id: u64, watermark: Option<Watermark>) -> SectionBoundary {
    SectionBoundary {
        id: SectionId::new(node(id)),
        page_size: PageSize {
            width_twips: 12_240,
            height_twips: 15_840,
        },
        page_margins: PageMargins {
            top_twips: 1_440,
            bottom_twips: 1_440,
            start_twips: 1_440,
            end_twips: 1_440,
            header_twips: None,
            footer_twips: None,
            gutter_twips: None,
        },
        columns: SectionColumns {
            count: 1,
            space_twips: None,
            separator: None,
            equal_width: None,
            columns: Vec::new(),
        },
        headers: Vec::new(),
        footers: Vec::new(),
        section_type: None,
        title_page: None,
        vertical_alignment: None,
        page_numbering: Default::default(),
        doc_grid: Default::default(),
        orientation: None,
        paper_source: Default::default(),
        page_borders: Default::default(),
        line_numbering: Default::default(),
        watermark,
        footnote_props: Default::default(),
        endnote_props: Default::default(),
        text_direction: None,
        bidi: false,
        section_change: None,
    }
}

fn draft(layout: WatermarkLayout, semi_transparent: bool) -> Watermark {
    Watermark {
        content: WatermarkContent::Text(WatermarkText {
            text: "DRAFT".to_owned(),
            font: None,
            size_half_points: None,
            color: Rgba {
                r: 192,
                g: 192,
                b: 192,
                a: 255,
            },
            bold: false,
            italic: false,
            shape_box: None,
        }),
        layout,
        semi_transparent,
    }
}

fn document(watermark: Option<Watermark>) -> Document {
    let mut definitions = Definitions::default();
    definitions.sections.push(section(900, watermark));
    Document::new(
        node(1000),
        vec![
            paragraph(1, "page one", false),
            paragraph(3, "page two", true),
            paragraph(5, "page three", true),
        ],
        definitions,
    )
    .expect("valid document")
}

fn paginate(document: &Document) -> misty_office::docs::layout::page::PaginatedLayout {
    paginate_document(document, &ParleyShaper::new())
}

#[test]
fn a_document_without_a_watermark_has_no_stamp_on_any_page() {
    let doc = document(None);
    let layout = paginate(&doc);
    assert_eq!(layout.pages.len(), 3);
    for page in &layout.pages {
        assert!(page.watermark.is_none());
    }
}

#[test]
fn the_watermark_is_stamped_on_every_page_of_the_section() {
    let doc = document(Some(draft(WatermarkLayout::Diagonal, true)));
    let layout = paginate(&doc);
    assert_eq!(layout.pages.len(), 3, "three pages to stamp");
    for (index, page) in layout.pages.iter().enumerate() {
        let stamp = page
            .watermark
            .as_ref()
            .unwrap_or_else(|| panic!("page {} carries no watermark", index + 1));
        let PlacedWatermarkContent::Text { runs } = &stamp.content else {
            panic!("a text watermark resolves to text");
        };
        assert!(
            runs.iter().any(|run| !run.glyphs.is_empty()),
            "page {} stamped no glyphs",
            index + 1
        );
    }
}

fn behind_text_picture() -> misty_office::docs::layout::page::PlacedAnchor {
    use misty_office::docs::layout::page::{AnchorContent, AnchorZ, PlacedAnchor};
    use misty_office::docs::layout::units::{Point, Rect, Size, Twip};
    PlacedAnchor {
        node: None,
        content: AnchorContent::Image {
            media: "decoration.png".to_owned(),
            crop: None,
            border: None,
            opacity: None,
        },
        rect: Rect::new(
            Point::new(Twip(0), Twip(0)),
            Size::new(Twip(12_240), Twip(15_840)),
        ),
        behind_doc: true,
        z: AnchorZ {
            relative_height: 1,
            order: 0,
        },
        descr: None,
        transform: None,
        shadow: None,
    }
}

#[test]
fn the_stamp_paints_last_and_multiplies() {
    let doc = document(Some(draft(WatermarkLayout::Diagonal, true)));
    let mut layout = paginate(&doc);
    layout.pages[0].anchored.push(behind_text_picture());
    let list = compose_page(&layout.pages[0]);

    let open = list
        .items
        .iter()
        .position(|item| matches!(item, PaintItem::PushLayer { .. }))
        .expect("the stamp opens a layer");
    let close = list
        .items
        .iter()
        .position(|item| matches!(item, PaintItem::PopLayer))
        .expect("the layer closes");

    assert_eq!(
        close,
        list.items.len() - 1,
        "the stamp must be the LAST thing painted; {} item(s) follow it",
        list.items.len() - 1 - close
    );
    assert!(
        list.items[open..close]
            .iter()
            .any(|item| matches!(item, PaintItem::Glyphs { .. })),
        "the stamp's glyphs are inside its own layer"
    );
    assert!(
        list.items[..open]
            .iter()
            .any(|item| matches!(item, PaintItem::Image { .. })),
        "the behind-text picture paints before the stamp"
    );

    let Some(PaintItem::PushLayer { blend, transform }) = list.items.get(open) else {
        panic!("a layer");
    };
    assert_eq!(
        *blend,
        LayerBlend::Multiply,
        "a normal-blended stamp on top would dim the text; multiplication cannot"
    );
    assert!(transform.is_some(), "and this one is the diagonal");
}

#[test]
fn a_horizontal_watermark_carries_no_rotation() {
    let doc = document(Some(draft(WatermarkLayout::Horizontal, true)));
    let layout = paginate(&doc);
    assert!(
        layout.pages[0]
            .watermark
            .as_ref()
            .expect("a stamp")
            .transform
            .is_none(),
        "level means no transform at all, not a zero-degree one"
    );
    let list = compose_page(&layout.pages[0]);
    let open = list
        .items
        .iter()
        .position(|item| matches!(item, PaintItem::PushLayer { .. }))
        .expect("a level stamp still opens a layer");
    let Some(PaintItem::PushLayer { transform, blend }) = list.items.get(open) else {
        panic!("a layer");
    };
    assert!(
        transform.is_none(),
        "level means no transform at all, not a zero-degree one"
    );
    assert_eq!(*blend, LayerBlend::Multiply);
}

#[test]
fn diagonal_rotates_about_the_page_centre_by_words_own_angle() {
    let doc = document(Some(draft(WatermarkLayout::Diagonal, false)));
    let layout = paginate(&doc);
    let transform = layout.pages[0]
        .watermark
        .as_ref()
        .expect("a stamp")
        .transform
        .expect("a diagonal stamp rotates");
    assert_eq!(transform.rotation, 315 * 60_000);
    assert!(!transform.flip_h && !transform.flip_v);
    assert_eq!(transform.center.x.raw(), 12_240 / 2);
    assert_eq!(transform.center.y.raw(), 15_840 / 2);
}

#[test]
fn semitransparent_halves_the_ink_and_opaque_leaves_it_alone() {
    let faint = paginate(&document(Some(draft(WatermarkLayout::Diagonal, true))));
    let solid = paginate(&document(Some(draft(WatermarkLayout::Diagonal, false))));

    let alpha = |layout: &misty_office::docs::layout::page::PaginatedLayout| {
        let PlacedWatermarkContent::Text { runs } =
            &layout.pages[0].watermark.as_ref().expect("a stamp").content
        else {
            panic!("text");
        };
        runs.first().expect("a run").color[3]
    };
    assert_eq!(alpha(&solid), 255, "an opaque stamp keeps its own alpha");
    assert_eq!(alpha(&faint), 128, "Word's `<v:fill opacity=\".5\"/>`");
}

fn auto_advance(width_twips: i32, height_twips: i32) -> i32 {
    let mut definitions = Definitions::default();
    let mut boundary = section(900, Some(draft(WatermarkLayout::Diagonal, true)));
    boundary.page_size = PageSize {
        width_twips,
        height_twips,
    };
    definitions.sections.push(boundary);
    let doc = Document::new(
        node(1000),
        vec![paragraph(1, "page one", false)],
        definitions,
    )
    .expect("valid document");
    let layout = paginate(&doc);
    let PlacedWatermarkContent::Text { runs } =
        &layout.pages[0].watermark.as_ref().expect("a stamp").content
    else {
        panic!("text");
    };
    runs.iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| glyph.advance.raw())
        .sum()
}

#[test]
fn an_auto_sized_diagonal_stamp_fits_inside_the_page() {
    for (name, w, h) in [("US Letter", 12_240, 15_840), ("A4", 11_906, 16_838)] {
        let advance = auto_advance(w, h);
        assert!(advance > 0, "{name}: nothing was stamped");

        let cos45 = std::f32::consts::FRAC_1_SQRT_2;
        let box_w = (advance as f32 * cos45) as i32;
        let box_h = box_w;
        assert!(
            box_w <= w,
            "{name}: the stamp is {box_w} twips across a {w}-twip page — it runs off \
             the side edges by {} twips",
            box_w - w
        );
        assert!(box_h <= h, "{name}: the stamp is taller than the page");

        let shorter = w.min(h);
        assert!(
            box_w > shorter / 2,
            "{name}: a {box_w}-twip stamp on a {shorter}-twip edge is not a watermark"
        );
    }
}

#[test]
fn an_explicitly_sized_stamp_is_not_rescaled() {
    let mut watermark = draft(WatermarkLayout::Horizontal, false);
    let WatermarkContent::Text(text) = &mut watermark.content else {
        panic!("text");
    };
    text.size_half_points = Some(24);

    let layout = paginate(&document(Some(watermark)));
    let PlacedWatermarkContent::Text { runs } =
        &layout.pages[0].watermark.as_ref().expect("a stamp").content
    else {
        panic!("text");
    };
    let run = runs.first().expect("a run");
    assert_eq!(run.size.raw(), 240, "12pt in twips, as authored");
    let advance: i32 = runs
        .iter()
        .flat_map(|r| r.glyphs.iter())
        .map(|g| g.advance.raw())
        .sum();
    assert!(
        advance < 12_240 / 2,
        "a 12pt stamp stays small ({advance} twips) rather than being fitted to the page"
    );
}

#[test]
fn the_pass_is_idempotent_so_repagination_matches_pagination() {
    let doc = document(Some(draft(WatermarkLayout::Diagonal, true)));
    let first = paginate(&doc);
    let second = paginate(&doc);
    assert_eq!(first.pages[0].watermark, second.pages[0].watermark);
}

fn stamp_extent(watermark: Watermark, width_twips: i32, height_twips: i32) -> (i32, i32) {
    let mut definitions = Definitions::default();
    let mut boundary = section(900, Some(watermark));
    boundary.page_size = PageSize {
        width_twips,
        height_twips,
    };
    definitions.sections.push(boundary);
    let doc = Document::new(
        node(1000),
        vec![paragraph(1, "page one", false)],
        definitions,
    )
    .expect("valid document");
    let layout = paginate(&doc);
    let PlacedWatermarkContent::Text { runs } =
        &layout.pages[0].watermark.as_ref().expect("a stamp").content
    else {
        panic!("text");
    };
    let advance = runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| glyph.advance.raw())
        .sum();
    let height = runs
        .iter()
        .map(|run| run.ascent.raw() + run.descent.raw())
        .max()
        .unwrap_or(0);
    (advance, height)
}

fn rotated_box_fits(advance: i32, height: i32, w: i32, h: i32) -> bool {
    let cos45 = std::f32::consts::FRAC_1_SQRT_2;
    let across = (advance + height) as f32 * cos45;
    across <= w as f32 && across <= h as f32
}

#[test]
fn an_auto_sized_stamp_fills_its_authored_box() {
    let mut watermark = draft(WatermarkLayout::Diagonal, true);
    let WatermarkContent::Text(text) = &mut watermark.content else {
        panic!("text");
    };
    text.shape_box = Some(WatermarkBox {
        width_twips: 10_557,
        height_twips: 2_639,
    });
    let (advance, height) = stamp_extent(watermark, 12_240, 15_840);
    let error = (advance - 10_557).abs() as f32 / 10_557.0;
    assert!(
        error < 0.005,
        "the stamp is {advance} twips long; its authored box is 10,557 ({:.1}% off)",
        error * 100.0
    );
    assert!(
        rotated_box_fits(advance, height, 12_240, 15_840),
        "the turned stamp, glyph height included, stays on the page"
    );
}

#[test]
fn an_auto_sized_stamp_without_a_box_stays_inside_the_page_with_its_height() {
    for (name, w, h) in [("US Letter", 12_240, 15_840), ("A4", 11_906, 16_838)] {
        let (advance, height) = stamp_extent(draft(WatermarkLayout::Diagonal, true), w, h);
        assert!(height > 0, "{name}: the stamp has glyph height");
        assert!(
            rotated_box_fits(advance, height, w, h),
            "{name}: a {advance}x{height}-twip stamp turned 45 degrees runs off a {w}x{h} page"
        );
    }
}
