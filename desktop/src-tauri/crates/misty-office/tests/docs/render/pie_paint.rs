// SPDX-License-Identifier: Apache-2.0

use misty_office::docs::layout::compose::compose_page;
use misty_office::docs::layout::document_layout::paginate_document;
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::{
    Axis, BlockNode, Chart, ChartCoverage, ChartGroup, ChartGroupKind, ChartId, ChartValue,
    DataRange, Definitions, DisplayBlanks, Document, EmbeddedKind, EmbeddedObject, EmbeddedPart,
    Extent, InlineNode, PlotArea, Series,
};
use misty_office::docs::render::{BundledFontSource, MapMediaSource, Surface, render};

const DPI: f32 = 96.0;

const ACCENTS: [[u8; 3]; 3] = [[0x44, 0x72, 0xC4], [0xED, 0x7D, 0x31], [0xA5, 0xA5, 0xA5]];

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).unwrap()
}

fn chart(kind: ChartGroupKind, values: &[&str]) -> Chart {
    Chart {
        font: None,
        chart_retained: Default::default(),
        namespaces: Default::default(),
        space_retained: Default::default(),
        object: node(901),
        coverage: ChartCoverage::Partial,
        title: None,
        auto_title_deleted: true,
        plot_area: PlotArea {
            retained: Default::default(),
            groups: vec![ChartGroup {
                retained: Default::default(),
                kind,
                series: vec![Series {
                    index: 0,
                    order: 0,
                    values: DataRange {
                        formula: None,
                        point_count: u32::try_from(values.len()).unwrap(),
                        points: values
                            .iter()
                            .enumerate()
                            .map(|(index, value)| {
                                (
                                    u32::try_from(index).unwrap(),
                                    ChartValue::Number((*value).to_owned()),
                                )
                            })
                            .collect(),
                        number_format: None,
                    },
                    ..Series::default()
                }],
                axis_ids: Vec::new(),
                vary_colors: false,
            }],
            axes: Vec::<Axis>::new(),
        },
        legend: None,
        plot_visible_only: true,
        display_blanks_as: DisplayBlanks::Gap,
        vary_colors: false,
        external_data: None,
        dirty: false,
    }
}

fn document(kind: ChartGroupKind, values: &[&str]) -> Document {
    let object = node(901);
    let mut definitions = Definitions::default();
    let mut projection = chart(kind, values);
    projection.object = object;
    definitions
        .charts
        .insert(ChartId::new(node(902)), projection);
    Document::new(
        node(1_000),
        vec![BlockNode::Paragraph(
            misty_office::docs::model::v1::Paragraph {
                id: node(1),
                properties: misty_office::docs::model::v1::ParagraphProperties::default().into(),
                inlines: vec![InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
                id: object,
                kind: EmbeddedKind::Chart,
                part: EmbeddedPart {
                    relationship_id: "rId4".to_owned(),
                    relationship_type:
                        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
                            .to_owned(),
                    part_name: "word/charts/chart1.xml".to_owned(),
                },
                extra_parts: Vec::new(),
                preview: None,
                extent: Extent {
                    width_emu: 3_657_600,
                    height_emu: 3_657_600,
                },
                prog_id: None,
                anchor: None,
                relative_height: None,
            }))],
            },
        )],
        definitions,
    )
    .expect("a chart-bearing document is valid")
}

fn paint(kind: ChartGroupKind, values: &[&str]) -> (u32, u32, Vec<u8>) {
    let doc = document(kind, values);
    let pages = paginate_document(&doc, &ParleyShaper::new());
    let page = pages.pages.first().expect("the document paginates");
    let width = page.page_size.width.to_device_px(DPI).ceil() as u32;
    let height = page.page_size.height.to_device_px(DPI).ceil() as u32;
    let mut surface = Surface::new(width, height).expect("a page-sized surface");
    render(
        &compose_page(page),
        &mut surface,
        DPI,
        &BundledFontSource,
        &MapMediaSource::default(),
    );
    (width, height, surface.data().to_vec())
}

fn area_of(pixels: &[u8], rgb: [u8; 3], tolerance: i32) -> usize {
    pixels
        .chunks_exact(4)
        .filter(|pixel| {
            pixel[3] > 0
                && (0..3).all(|channel| {
                    (i32::from(pixel[channel]) - i32::from(rgb[channel])).abs() <= tolerance
                })
        })
        .count()
}

#[test]
fn three_equal_slices_paint_three_equal_sectors_that_fill_the_disc() {
    let (_, _, pixels) = paint(
        ChartGroupKind::Pie {
            first_slice_angle: 0,
        },
        &["1", "1", "1"],
    );
    let areas: Vec<usize> = ACCENTS
        .iter()
        .map(|accent| area_of(&pixels, *accent, 6))
        .collect();
    for (index, area) in areas.iter().enumerate() {
        assert!(
            *area > 2_000,
            "accent {index} must paint a real sector, got {area} px of {areas:?}"
        );
    }
    let total: usize = areas.iter().sum();
    let largest = *areas.iter().max().expect("three areas");
    let smallest = *areas.iter().min().expect("three areas");
    assert!(
        largest - smallest < total / 20,
        "three equal values must paint three equal sectors, got {areas:?}"
    );
    assert!(
        total > 60_000,
        "three sectors must cover the disc, got {total} px across {areas:?}"
    );
}

#[test]
fn a_doughnut_leaves_a_hole_of_unpainted_background_at_its_centre() {
    let hole_centre_is_coloured = |kind: ChartGroupKind| {
        let (width, height, pixels) = paint(kind, &["1", "1", "1"]);
        let mut min = (u32::MAX, u32::MAX);
        let mut max = (0u32, 0u32);
        for (index, pixel) in pixels.chunks_exact(4).enumerate() {
            let index = u32::try_from(index).unwrap();
            let (x, y) = (index % width, index / width);
            if ACCENTS.iter().any(|accent| {
                (0..3).all(|channel| {
                    (i32::from(pixel[channel]) - i32::from(accent[channel])).abs() <= 6
                })
            }) {
                min = (min.0.min(x), min.1.min(y));
                max = (max.0.max(x), max.1.max(y));
            }
        }
        assert!(max.0 > min.0 && max.1 > min.1, "something must be painted");
        assert!(height > 0);
        let centre = ((min.0 + max.0) / 2, (min.1 + max.1) / 2);
        let mut coloured = 0usize;
        for dy in -3i32..=3 {
            for dx in -3i32..=3 {
                let x = u32::try_from(i32::try_from(centre.0).unwrap() + dx).unwrap();
                let y = u32::try_from(i32::try_from(centre.1).unwrap() + dy).unwrap();
                let offset = ((y * width + x) * 4) as usize;
                let pixel = &pixels[offset..offset + 4];
                if ACCENTS.iter().any(|accent| {
                    (0..3).all(|channel| {
                        (i32::from(pixel[channel]) - i32::from(accent[channel])).abs() <= 6
                    })
                }) {
                    coloured += 1;
                }
            }
        }
        coloured
    };

    let pie = hole_centre_is_coloured(ChartGroupKind::Pie {
        first_slice_angle: 0,
    });
    let doughnut = hole_centre_is_coloured(ChartGroupKind::Doughnut {
        first_slice_angle: 0,
        hole_size: 50,
    });
    assert!(
        pie > 20,
        "a pie's centre is inside its wedges and must be coloured, got {pie}/49"
    );
    assert_eq!(
        doughnut, 0,
        "a doughnut's hole must be unpainted background, got {doughnut}/49 coloured"
    );
}

#[test]
fn a_zero_valued_category_paints_no_sector_at_all() {
    let (_, _, pixels) = paint(
        ChartGroupKind::Pie {
            first_slice_angle: 0,
        },
        &["1", "0", "1"],
    );
    let first = area_of(&pixels, ACCENTS[0], 6);
    let zero = area_of(&pixels, ACCENTS[1], 6);
    let third = area_of(&pixels, ACCENTS[2], 6);
    assert!(
        first > 2_000 && third > 2_000,
        "the two non-zero categories must still paint, got {first} and {third}"
    );
    assert_eq!(
        zero, 0,
        "a zero-valued category must paint nothing, got {zero} px of accent 2"
    );
}

#[test]
fn a_pie_is_painted_instead_of_the_chart_placeholder_text() {
    use misty_office::docs::layout::display::PaintItem;
    let doc = document(
        ChartGroupKind::Pie {
            first_slice_angle: 0,
        },
        &["1", "2", "3"],
    );
    let pages = paginate_document(&doc, &ParleyShaper::new());
    let list = compose_page(pages.pages.first().expect("a page"));
    let glyphs = list
        .items
        .iter()
        .filter(|item| matches!(item, PaintItem::Glyphs { .. }))
        .count();
    assert_eq!(
        glyphs, 0,
        "a pie with no title, legend or data labels paints no text at all - a \
         glyph run here is the `[chart]` placeholder surviving alongside the chart"
    );
    let curved = list
        .items
        .iter()
        .filter(|item| match item {
            PaintItem::Shape {
                geometry: misty_office::docs::layout::display::ShapeGeometry::Path { commands, .. },
                ..
            } => commands.iter().any(|command| {
                matches!(
                    command,
                    misty_office::docs::layout::display::PathCommand::CubicTo { .. }
                )
            }),
            _ => false,
        })
        .count();
    assert_eq!(curved, 3, "three values paint three curved sectors");
}
