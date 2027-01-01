use std::collections::BTreeMap;

use misty_office::docs::export::{
    export_document, write_document, write_document_with_retained_parts,
};
use misty_office::docs::import::{
    ImportConfig, ImportMode, RetainedPart, RetainedParts, import_package,
};
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::Document;
use misty_office::docs::model::v1::{
    Axis, AxisKind, AxisPosition, BarDirection, BarGrouping, BlockNode, Chart, ChartCoverage,
    ChartGroup, ChartGroupKind, ChartId, ChartLine, ChartText, ChartTitle, ChartValue, Color,
    DataLabelPosition, DataLabels, DataRange, Definitions, DisplayBlanks, EmbeddedKind,
    EmbeddedObject, EmbeddedPart, Extent, Grouping, InlineNode, Legend, LegendPosition, Paragraph,
    ParagraphProperties, PlotArea, RgbColor, ScatterStyle, Series, ThemeColor, ThemeColorRef,
    TickLabelPosition, TickMark,
};
use misty_office::docs::model::v1::{ChartFont, DashStyle, Trendline, TrendlineKind};
use misty_office::docs::model::v1::{ErrorBarDirection, ErrorBarType, ErrorBars, ErrorValueType};
use misty_office::docs::ooxml::{DocxPackage, PackageLimits};

const CHART_PART: &str = "word/charts/chart7.xml";
const CHART_CT: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const CHART_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
const PACKAGE_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package";

fn id(counter: u64) -> NodeId {
    NodeId::from_parts(1, counter).expect("a test node id")
}

fn chart_object(object: NodeId) -> EmbeddedObject {
    EmbeddedObject {
        id: object,
        kind: EmbeddedKind::Chart,
        part: EmbeddedPart {
            relationship_id: "rIdChart7".to_owned(),
            relationship_type: CHART_REL_TYPE.to_owned(),
            part_name: CHART_PART.to_owned(),
        },
        extra_parts: Vec::new(),
        preview: None,
        extent: Extent {
            width_emu: 4_572_000,
            height_emu: 2_743_200,
        },
        prog_id: None,
        anchor: None,
        relative_height: None,
    }
}

fn document_with(projection: Chart) -> Document {
    let object = projection.object;
    let mut definitions = Definitions::default();
    definitions.charts.insert(ChartId::new(id(4)), projection);
    Document::new(
        id(1),
        vec![BlockNode::Paragraph(Paragraph {
            id: id(2),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::EmbeddedObject(Box::new(chart_object(object)))],
        })],
        definitions,
    )
    .expect("a chart object plus its projection is a valid document")
}

fn numbers(values: &[&str]) -> DataRange {
    DataRange {
        formula: None,
        point_count: values.len() as u32,
        points: values
            .iter()
            .enumerate()
            .map(|(index, value)| (index as u32, ChartValue::Number((*value).to_owned())))
            .collect(),
        number_format: None,
    }
}

fn labels(values: &[&str]) -> DataRange {
    DataRange {
        formula: None,
        point_count: values.len() as u32,
        points: values
            .iter()
            .enumerate()
            .map(|(index, value)| (index as u32, ChartValue::Text((*value).to_owned())))
            .collect(),
        number_format: None,
    }
}

fn axes() -> Vec<Axis> {
    vec![
        Axis {
            id: 1,
            kind: AxisKind::Category,
            position: Some(AxisPosition::Bottom),
            cross_axis_id: Some(2),
            ..Axis::default()
        },
        Axis {
            id: 2,
            kind: AxisKind::Value,
            position: Some(AxisPosition::Left),
            major_gridlines: true,
            cross_axis_id: Some(1),
            ..Axis::default()
        },
    ]
}

fn projection(object: NodeId, group: ChartGroupKind) -> Chart {
    let pie = matches!(
        group,
        ChartGroupKind::Pie { .. } | ChartGroupKind::Doughnut { .. }
    );
    let scatter = matches!(group, ChartGroupKind::Scatter { .. });
    Chart {
        font: None,
        chart_retained: Default::default(),
        namespaces: Default::default(),
        space_retained: Default::default(),
        object,
        coverage: ChartCoverage::Complete,
        title: None,
        auto_title_deleted: true,
        plot_area: PlotArea {
            retained: Default::default(),
            groups: vec![ChartGroup {
                retained: Default::default(),
                kind: group,
                series: vec![Series {
                    index: 0,
                    order: 0,
                    name: Some(ChartText {
                        text: "Series 1".to_owned(),
                        formula: None,
                    }),
                    categories: if scatter {
                        None
                    } else {
                        Some(labels(&["1st Qtr", "2nd Qtr", "3rd Qtr", "4th Qtr"]))
                    },
                    values: numbers(&["4.3", "2.5", "3.50", "4.5"]),
                    x_values: if scatter {
                        Some(numbers(&["0.7", "1.8", "2.6", "3.1"]))
                    } else {
                        None
                    },
                    ..Series::default()
                }],
                axis_ids: if pie { Vec::new() } else { vec![1, 2] },
                vary_colors: pie,
            }],
            axes: if pie { Vec::new() } else { axes() },
        },
        legend: Some(Legend {
            font: None,
            retained: Default::default(),
            position: LegendPosition::Bottom,
            overlay: false,
        }),
        plot_visible_only: true,
        display_blanks_as: DisplayBlanks::Gap,
        vary_colors: false,
        external_data: None,
        dirty: false,
    }
}

fn round_trip(document: &Document) -> misty_office::docs::import::Import {
    let written = write_document(document, &BTreeMap::new()).expect("the document writes");
    reopen(&written)
}

fn reopen(written: &[u8]) -> misty_office::docs::import::Import {
    let mut package =
        DocxPackage::open(written, PackageLimits::default()).expect("the written package opens");
    import_package(
        &mut package,
        ImportConfig {
            mode: ImportMode::Retention,
            ..ImportConfig::default()
        },
    )
    .expect("the written package reopens")
}

fn reopened_projection(import: &misty_office::docs::import::Import) -> Chart {
    let charts: Vec<&Chart> = import
        .document
        .definitions()
        .charts
        .iter()
        .map(|(_, chart)| chart)
        .collect();
    assert_eq!(
        charts.len(),
        1,
        "the reopened document must hold exactly one chart projection"
    );
    charts[0].clone()
}

fn reopened_object(import: &misty_office::docs::import::Import) -> EmbeddedObject {
    import
        .document
        .body()
        .iter()
        .filter_map(|block| match block {
            BlockNode::Paragraph(paragraph) => Some(&paragraph.inlines),
            _ => None,
        })
        .flatten()
        .find_map(|inline| match inline {
            InlineNode::EmbeddedObject(object) => Some((**object).clone()),
            _ => None,
        })
        .expect("the written chart reopens as an embedded object")
}

fn unbound(mut chart: Chart) -> Chart {
    chart.external_data = None;
    for group in &mut chart.plot_area.groups {
        for series in &mut group.series {
            series.values.formula = None;
            if let Some(range) = series.categories.as_mut() {
                range.formula = None;
            }
            if let Some(range) = series.x_values.as_mut() {
                range.formula = None;
            }
            if let Some(name) = series.name.as_mut() {
                name.formula = None;
            }
        }
    }
    chart
}

fn assert_bound_to_a_workbook(written: &[u8], after: &Chart, rows: usize) {
    let external = after
        .external_data
        .as_ref()
        .expect("a written chart must name its embedded workbook, or Word's Edit Data fails");
    let mut package =
        DocxPackage::open(written, PackageLimits::default()).expect("the package opens");
    let bytes = package
        .read_part(&external.part_name)
        .unwrap_or_else(|_| panic!("the workbook {} is not in the package", external.part_name));
    assert!(
        bytes.starts_with(b"PK"),
        "the workbook part is not a ZIP package"
    );
    assert_eq!(
        package.content_type(&external.part_name),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    );
    let series = &after.plot_area.groups[0].series[0];
    assert_eq!(
        series.values.formula.as_deref(),
        Some(format!("Sheet1!$B$2:$B${}", rows + 1).as_str()),
        "the series must read its values from the workbook's column B"
    );
}

fn workbook_cells(workbook: &[u8]) -> Vec<(String, String)> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(workbook)).expect("the workbook is a ZIP");
    let mut sheet = String::new();
    std::io::Read::read_to_string(
        &mut archive
            .by_name("xl/worksheets/sheet1.xml")
            .expect("the workbook has a sheet"),
        &mut sheet,
    )
    .expect("the sheet is UTF-8");
    let mut cells = Vec::new();
    for chunk in sheet.split("<c r=\"").skip(1) {
        let reference = chunk.split('"').next().unwrap_or_default().to_owned();
        let text = chunk
            .split_once("<v>")
            .or_else(|| chunk.split_once("<t xml:space=\"preserve\">"))
            .and_then(|(_, rest)| rest.split('<').next())
            .unwrap_or_default()
            .to_owned();
        cells.push((reference, text));
    }
    cells
}

#[test]
fn every_modeled_chart_family_writes_a_part_that_reads_back_as_the_same_chart() {
    let families = [
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
        ChartGroupKind::Bar {
            direction: BarDirection::Bar,
            grouping: BarGrouping::Stacked,
            gap_width: 182,
            overlap: 100,
        },
        ChartGroupKind::Line {
            grouping: Grouping::Standard,
            marker: true,
        },
        ChartGroupKind::Area {
            grouping: Grouping::Stacked,
        },
        ChartGroupKind::Pie {
            first_slice_angle: 90,
        },
        ChartGroupKind::Doughnut {
            first_slice_angle: 0,
            hole_size: 75,
        },
        ChartGroupKind::Scatter {
            style: ScatterStyle::LineMarker,
        },
    ];
    for group in families {
        let before = projection(id(3), group);
        let document = document_with(before.clone());
        let written = write_document(&document, &BTreeMap::new()).expect("the document writes");
        let import = reopen(&written);
        let after = reopened_projection(&import);
        assert_bound_to_a_workbook(&written, &after, 4);
        assert_eq!(
            unbound(after.clone()),
            before,
            "a {group:?} chart did not survive the package round trip"
        );
        assert_eq!(after.coverage, ChartCoverage::Complete, "{group:?}");
        assert_eq!(
            reopened_object(&import).kind,
            EmbeddedKind::Chart,
            "the {group:?} chart's drawing must reopen as a chart object"
        );
    }
}

#[test]
fn a_floating_chart_keeps_its_anchor_through_a_save() {
    use misty_office::docs::model::v1::{
        AnchorHorizontal, AnchorVertical, DrawingAnchor, HorizontalAnchor, HorizontalPosition,
        VerticalAlign, VerticalAnchor, VerticalPosition, WrapDistances, WrapMode, WrapSide,
    };
    let anchor = DrawingAnchor {
        horizontal: AnchorHorizontal {
            relative_from: HorizontalAnchor::Margin,
            position: HorizontalPosition::Offset(914_400),
        },
        vertical: AnchorVertical {
            relative_from: VerticalAnchor::Paragraph,
            position: VerticalPosition::Align(VerticalAlign::Top),
        },
        wrap: WrapMode::Square,
        wrap_text: Some(WrapSide::BothSides),
        wrap_distances: WrapDistances {
            top_emu: 0,
            bottom_emu: 0,
            start_emu: 114_300,
            end_emu: 114_300,
        },
        behind_doc: false,
        wrap_polygon: None,
        allow_overlap: true,
    };
    let before = projection(
        id(3),
        ChartGroupKind::Pie {
            first_slice_angle: 0,
        },
    );
    let object = before.object;
    let mut definitions = Definitions::default();
    definitions.charts.insert(ChartId::new(id(4)), before);
    let mut floating = chart_object(object);
    floating.anchor = Some(anchor.clone());
    floating.relative_height = Some(251_658_240);
    let document = Document::new(
        id(1),
        vec![BlockNode::Paragraph(Paragraph {
            id: id(2),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::EmbeddedObject(Box::new(floating))],
        })],
        definitions,
    )
    .expect("a floating chart is a valid document");

    let reopened = reopened_object(&round_trip(&document));
    assert_eq!(
        reopened.anchor,
        Some(anchor),
        "the chart reopens floating, where it was"
    );
    assert_eq!(
        reopened.relative_height,
        Some(251_658_240),
        "with its z-order key"
    );
    assert_eq!(reopened.kind, EmbeddedKind::Chart);
    assert_eq!(reopened.extent.width_emu, 4_572_000, "and its size");
}

#[test]
fn the_generated_chart_part_is_in_the_package_declared_and_referenced_once() {
    let document = document_with(projection(
        id(3),
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
    ));
    let written = write_document(&document, &BTreeMap::new()).expect("the document writes");
    let mut package =
        DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");

    let part = package
        .read_part(CHART_PART)
        .unwrap_or_else(|_| panic!("{CHART_PART} must be in the package"));
    let xml = String::from_utf8(part).expect("the chart part is UTF-8");
    assert!(
        xml.starts_with("<c:chartSpace"),
        "the generated part must be a chart space, got: {}",
        &xml[..xml.len().min(80)]
    );

    assert_eq!(
        package.content_type(CHART_PART),
        Some(CHART_CT),
        "the generated chart part must declare the chart content type"
    );

    let rels = String::from_utf8(
        package
            .read_part("word/_rels/document.xml.rels")
            .expect("the document rels part reads"),
    )
    .expect("the rels part is UTF-8");
    assert_eq!(
        rels.matches("charts/chart7.xml").count(),
        1,
        "the chart relationship must be emitted exactly once: {rels}"
    );
    assert!(
        rels.contains(r#"Id="rIdChart7""#),
        "the relationship must carry the node's own id: {rels}"
    );
    assert!(
        rels.contains(CHART_REL_TYPE),
        "the relationship must carry the chart relationship type: {rels}"
    );
}

#[test]
fn a_fully_dressed_chart_round_trips_its_formatting_labels_and_axis_bounds() {
    let mut before = projection(
        id(3),
        ChartGroupKind::Line {
            grouping: Grouping::Standard,
            marker: false,
        },
    );
    before.title = Some(ChartTitle {
        font: None,
        retained: Default::default(),
        text: Some(ChartText {
            text: "Quarterly revenue".to_owned(),
            formula: None,
        }),
        overlay: true,
    });
    before.auto_title_deleted = false;
    before.plot_visible_only = false;
    before.display_blanks_as = DisplayBlanks::Span;
    before.legend = Some(Legend {
        font: None,
        retained: Default::default(),
        position: LegendPosition::TopRight,
        overlay: true,
    });
    let series = &mut before.plot_area.groups[0].series[0];
    series.fill = Some(Color::Rgb(RgbColor {
        r: 0x33,
        g: 0x55,
        b: 0xC4,
    }));
    series.line = Some(ChartLine {
        dash: None,
        color: Some(Color::Theme(ThemeColor {
            slot: ThemeColorRef::Accent3,
            theme_tint: None,
            theme_shade: None,
        })),
        width_emu: Some(28_575),
        no_fill: false,
    });
    series.smooth = true;
    series.data_labels = Some(DataLabels {
        show_value: true,
        show_category_name: false,
        show_series_name: true,
        show_percent: false,
        position: Some(DataLabelPosition::OutsideEnd),
    });
    series.values.number_format = Some("#,##0.00".to_owned());
    before.plot_area.axes[1].minimum = Some("0".to_owned());
    before.plot_area.axes[1].maximum = Some("5.0".to_owned());
    before.plot_area.axes[1].number_format = Some("0.0%".to_owned());
    before.plot_area.axes[1].major_tick_mark = TickMark::Cross;
    before.plot_area.axes[1].minor_tick_mark = TickMark::Inside;
    before.plot_area.axes[1].tick_label_position = TickLabelPosition::Low;
    before.plot_area.axes[0].deleted = true;

    let import = round_trip(&document_with(before.clone()));
    assert_eq!(
        unbound(reopened_projection(&import)),
        before,
        "a dressed chart lost something on the way through the package"
    );
}

#[test]
fn a_cached_number_keeps_its_lexical_form_through_the_writer() {
    let document = document_with(projection(
        id(3),
        ChartGroupKind::Area {
            grouping: Grouping::Standard,
        },
    ));
    let written = write_document(&document, &BTreeMap::new()).expect("the document writes");
    let mut package =
        DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");
    let xml = String::from_utf8(package.read_part(CHART_PART).expect("the chart part reads"))
        .expect("the chart part is UTF-8");
    assert!(
        xml.contains("<c:v>3.50</c:v>"),
        "the cached value lost its source spelling: {xml}"
    );
}

#[test]
fn a_sparse_cache_keeps_its_absent_indices_and_its_declared_blanks() {
    let mut before = projection(
        id(3),
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
    );
    let points = vec![
        (0, ChartValue::Number("1".to_owned())),
        (2, ChartValue::Blank),
        (3, ChartValue::Number("3".to_owned())),
    ];
    before.plot_area.groups[0].series[0].values = DataRange {
        formula: None,
        point_count: 6,
        points: points.clone(),
        number_format: None,
    };
    let import = round_trip(&document_with(before.clone()));
    let after = reopened_projection(&import);
    let values = &after.plot_area.groups[0].series[0].values;
    assert_eq!(
        values.point_count, 6,
        "the declared length must survive independently of the points written"
    );
    assert_eq!(
        values.points, points,
        "a sparse cache must come back with its own indices, absences and blanks"
    );
}

#[test]
fn a_range_with_a_formula_writes_a_ref_and_carries_the_formula_verbatim() {
    let mut before = projection(
        id(3),
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
    );
    {
        let series = &mut before.plot_area.groups[0].series[0];
        series.values.formula = Some("Sheet1!$B$2:$B$5".to_owned());
        series.categories.as_mut().expect("categories").formula =
            Some("Sheet1!$A$2:$A$5".to_owned());
        series.name = Some(ChartText {
            text: "Revenue".to_owned(),
            formula: Some("Sheet1!$B$1".to_owned()),
        });
    }
    let written = write_document(&document_with(before.clone()), &BTreeMap::new())
        .expect("the document writes");
    let mut package =
        DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");
    let xml = String::from_utf8(package.read_part(CHART_PART).expect("the chart part reads"))
        .expect("the chart part is UTF-8");
    assert!(
        xml.contains("<c:numRef><c:f>Sheet1!$B$2:$B$5</c:f>"),
        "a numeric range with a formula must be a numRef: {xml}"
    );
    assert!(
        xml.contains("<c:strRef><c:f>Sheet1!$A$2:$A$5</c:f>"),
        "a label range with a formula must be a strRef: {xml}"
    );
    assert!(
        !xml.contains("<c:numLit>") && !xml.contains("<c:strLit>"),
        "nothing should be written as a literal once every range has a formula: {xml}"
    );
    let import = reopen(&written);
    assert_eq!(
        reopened_projection(&import),
        before,
        "the verbatim formulas must come back unchanged"
    );
}

#[test]
fn a_partial_projection_is_not_regenerated_and_the_refusal_is_reported() {
    let mut projection = projection(
        id(3),
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
    );
    projection.coverage = ChartCoverage::Partial;
    assert!(
        !projection.coverage.permits_regeneration(),
        "the gate under test must actually refuse"
    );
    let export = export_document(&document_with(projection), &BTreeMap::new())
        .expect("the document still writes");
    let mut package =
        DocxPackage::open(&export.bytes, PackageLimits::default()).expect("the package opens");
    assert!(
        package.read_part(CHART_PART).is_err(),
        "a partial projection must not be written back as a part"
    );
    let ids: Vec<&str> = export
        .report
        .entries
        .iter()
        .map(|entry| entry.feature.as_str())
        .collect();
    assert!(
        ids.contains(&"docx.export.chart.partial_coverage_not_regenerated"),
        "the refusal must be reported, not silent: {ids:?}"
    );
}

#[test]
fn a_retained_chart_part_is_copied_verbatim_and_not_regenerated() {
    let content_types = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/></Types>"#;
    let document = br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><w:body><w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="304800"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rId5"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p></w:body></w:document>"#;
    let doc_rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="charts/chart1.xml"/></Relationships>"#;
    let chart = br#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/><c:ser><c:idx val="0"/><c:order val="0"/><c:val><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>4.30</c:v></c:pt></c:numLit></c:val></c:ser><c:gapWidth val="150"/><c:overlap val="-27"/><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx></c:plotArea></c:chart></c:chartSpace>"#;
    let source = zip_package(&[
        ("[Content_Types].xml", content_types.as_slice()),
        ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.as_slice()),
        ("word/document.xml", document.as_slice()),
        ("word/_rels/document.xml.rels", doc_rels.as_slice()),
        ("word/charts/chart1.xml", chart.as_slice()),
    ]);
    let mut source_package =
        DocxPackage::open(&source, PackageLimits::default()).expect("the source package opens");
    let import = import_package(
        &mut source_package,
        ImportConfig {
            mode: ImportMode::Retention,
            ..ImportConfig::default()
        },
    )
    .expect("the source package imports");
    assert!(
        !import.document.definitions().charts.is_empty(),
        "the fixture must project, or this test proves nothing about the race"
    );
    let written = write_document_with_retained_parts(
        &import.document,
        &BTreeMap::new(),
        &import.retained_parts,
    )
    .expect("the document writes");
    let mut package =
        DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");
    assert_eq!(
        package
            .read_part("word/charts/chart1.xml")
            .expect("the retained chart part reads"),
        chart.to_vec(),
        "a retained chart part must come back byte-identical, not regenerated"
    );
}

#[test]
fn the_chart_parts_own_rels_is_written_only_when_the_workbook_is_there() {
    let workbook = EmbeddedPart {
        relationship_id: "rId1".to_owned(),
        relationship_type: PACKAGE_REL_TYPE.to_owned(),
        part_name: "word/embeddings/Book1.xlsx".to_owned(),
    };
    let mut with_workbook = projection(
        id(3),
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
    );
    with_workbook.external_data = Some(workbook.clone());
    let mut foreign = with_workbook.clone();
    foreign.plot_area.groups[0].series[0].values.formula = Some("Data!$C$2:$C$5".to_owned());

    let written = write_document(&document_with(foreign.clone()), &BTreeMap::new())
        .expect("the document writes");
    let mut package =
        DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");
    assert!(
        package
            .read_part("word/charts/_rels/chart7.xml.rels")
            .is_err(),
        "no rels part may be written for a workbook the package does not contain"
    );

    let retained = RetainedParts {
        theme: None,
        parts: vec![RetainedPart {
            part_name: workbook.part_name.clone(),
            content_type: Some(
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned(),
            ),
            bytes: b"not a real workbook, and never opened".to_vec(),
            rels: None,
        }],
        relationships: Vec::new(),
    };
    let written =
        write_document_with_retained_parts(&document_with(foreign), &BTreeMap::new(), &retained)
            .expect("the document writes");
    let mut package =
        DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");
    let rels = String::from_utf8(
        package
            .read_part("word/charts/_rels/chart7.xml.rels")
            .expect("the chart's own rels part must be written"),
    )
    .expect("the rels part is UTF-8");
    assert!(
        rels.contains(r#"Target="../embeddings/Book1.xlsx""#),
        "the workbook target must be relative to the chart part: {rels}"
    );
    assert!(
        rels.contains(r#"Id="rId1""#) && rels.contains(PACKAGE_REL_TYPE),
        "the workbook relationship must keep its id and type: {rels}"
    );
    let chart_xml = String::from_utf8(package.read_part(CHART_PART).expect("the chart part reads"))
        .expect("the chart part is UTF-8");
    assert!(
        chart_xml.contains(r#"<c:externalData r:id="rId1">"#),
        "the chart must name the workbook it now has: {chart_xml}"
    );
}

const SCHEMA_ORDER: &[(&str, &[&str])] = &[
    (
        "chartSpace",
        &[
            "date1904",
            "lang",
            "roundedCorners",
            "style",
            "clrMapOvr",
            "pivotSource",
            "protection",
            "chart",
            "spPr",
            "txPr",
            "externalData",
            "printSettings",
            "userShapes",
            "extLst",
        ],
    ),
    (
        "chart",
        &[
            "title",
            "autoTitleDeleted",
            "pivotFmts",
            "view3D",
            "floor",
            "sideWall",
            "backWall",
            "plotArea",
            "legend",
            "plotVisOnly",
            "dispBlanksAs",
            "showDLblsOverMax",
            "extLst",
        ],
    ),
    ("title", &["tx", "layout", "overlay", "spPr", "txPr"]),
    ("rich", &["bodyPr", "lstStyle", "p"]),
    ("txPr", &["bodyPr", "lstStyle", "p"]),
    ("p", &["pPr", "r", "br", "fld", "endParaRPr"]),
    (
        "pPr",
        &[
            "lnSpc",
            "spcBef",
            "spcAft",
            "buClrTx",
            "buClr",
            "buSzTx",
            "buSzPct",
            "buSzPts",
            "buFontTx",
            "buFont",
            "buNone",
            "buAutoNum",
            "buChar",
            "buBlip",
            "tabLst",
            "defRPr",
            "extLst",
        ],
    ),
    ("r", &["rPr", "t"]),
    (
        "defRPr",
        &[
            "ln",
            "noFill",
            "solidFill",
            "gradFill",
            "blipFill",
            "pattFill",
            "grpFill",
            "effectLst",
            "effectDag",
            "highlight",
            "uLnTx",
            "uLn",
            "uFillTx",
            "uFill",
            "latin",
            "ea",
            "cs",
            "sym",
            "hlinkClick",
            "hlinkMouseOver",
            "rtl",
            "extLst",
        ],
    ),
    (
        "rPr",
        &[
            "ln",
            "noFill",
            "solidFill",
            "gradFill",
            "blipFill",
            "pattFill",
            "grpFill",
            "effectLst",
            "effectDag",
            "highlight",
            "uLnTx",
            "uLn",
            "uFillTx",
            "uFill",
            "latin",
            "ea",
            "cs",
            "sym",
            "hlinkClick",
            "hlinkMouseOver",
            "rtl",
            "extLst",
        ],
    ),
    (
        "trendline",
        &[
            "name",
            "spPr",
            "trendlineType",
            "order",
            "period",
            "forward",
            "backward",
            "intercept",
            "dispRSqr",
            "dispEq",
            "trendlineLbl",
            "extLst",
        ],
    ),
    (
        "trendlineLbl",
        &["layout", "tx", "numFmt", "spPr", "txPr", "extLst"],
    ),
    (
        "errBars",
        &[
            "errDir",
            "errBarType",
            "errValType",
            "noEndCap",
            "plus",
            "minus",
            "val",
            "spPr",
            "extLst",
        ],
    ),
    ("plus", &["numRef", "numLit"]),
    ("minus", &["numRef", "numLit"]),
    (
        "plotArea",
        &[
            "layout",
            "barChart",
            "lineChart",
            "areaChart",
            "pieChart",
            "doughnutChart",
            "scatterChart",
            "catAx",
            "valAx",
            "dateAx",
            "dTable",
            "spPr",
        ],
    ),
    (
        "barChart",
        &[
            "barDir",
            "grouping",
            "varyColors",
            "ser",
            "dLbls",
            "gapWidth",
            "overlap",
            "serLines",
            "axId",
        ],
    ),
    (
        "lineChart",
        &[
            "grouping",
            "varyColors",
            "ser",
            "dLbls",
            "dropLines",
            "hiLowLines",
            "upDownBars",
            "marker",
            "smooth",
            "axId",
        ],
    ),
    (
        "areaChart",
        &[
            "grouping",
            "varyColors",
            "ser",
            "dLbls",
            "dropLines",
            "axId",
        ],
    ),
    ("pieChart", &["varyColors", "ser", "dLbls", "firstSliceAng"]),
    (
        "doughnutChart",
        &["varyColors", "ser", "dLbls", "firstSliceAng", "holeSize"],
    ),
    (
        "scatterChart",
        &["scatterStyle", "varyColors", "ser", "dLbls", "axId"],
    ),
    (
        "ser",
        &[
            "idx",
            "order",
            "tx",
            "spPr",
            "marker",
            "explosion",
            "invertIfNegative",
            "pictureOptions",
            "dPt",
            "dLbls",
            "trendline",
            "errBars",
            "cat",
            "xVal",
            "val",
            "yVal",
            "shape",
            "smooth",
            "extLst",
        ],
    ),
    ("tx", &["strRef", "rich", "v"]),
    (
        "cat",
        &["multiLvlStrRef", "numRef", "numLit", "strRef", "strLit"],
    ),
    ("val", &["numRef", "numLit"]),
    ("xVal", &["numRef", "numLit"]),
    ("yVal", &["numRef", "numLit"]),
    ("strRef", &["f", "strCache", "extLst"]),
    ("numRef", &["f", "numCache", "extLst"]),
    ("strCache", &["ptCount", "pt", "extLst"]),
    ("strLit", &["ptCount", "pt", "extLst"]),
    ("numCache", &["formatCode", "ptCount", "pt", "extLst"]),
    ("numLit", &["formatCode", "ptCount", "pt", "extLst"]),
    ("pt", &["v"]),
    (
        "dLbls",
        &[
            "numFmt",
            "spPr",
            "txPr",
            "dLblPos",
            "showLegendKey",
            "showVal",
            "showCatName",
            "showSerName",
            "showPercent",
            "showBubbleSize",
            "separator",
            "showLeaderLines",
            "leaderLines",
        ],
    ),
    (
        "legend",
        &[
            "legendPos",
            "legendEntry",
            "layout",
            "overlay",
            "spPr",
            "txPr",
        ],
    ),
    (
        "catAx",
        &[
            "axId",
            "scaling",
            "delete",
            "axPos",
            "majorGridlines",
            "minorGridlines",
            "title",
            "numFmt",
            "majorTickMark",
            "minorTickMark",
            "tickLblPos",
            "spPr",
            "txPr",
            "crossAx",
        ],
    ),
    (
        "valAx",
        &[
            "axId",
            "scaling",
            "delete",
            "axPos",
            "majorGridlines",
            "minorGridlines",
            "title",
            "numFmt",
            "majorTickMark",
            "minorTickMark",
            "tickLblPos",
            "spPr",
            "txPr",
            "crossAx",
        ],
    ),
    ("scaling", &["logBase", "orientation", "max", "min"]),
    (
        "spPr",
        &[
            "xfrm",
            "custGeom",
            "prstGeom",
            "noFill",
            "solidFill",
            "gradFill",
            "ln",
        ],
    ),
    (
        "ln",
        &[
            "noFill",
            "solidFill",
            "gradFill",
            "pattFill",
            "prstDash",
            "custDash",
            "round",
            "bevel",
            "miter",
            "headEnd",
            "tailEnd",
            "extLst",
        ],
    ),
    (
        "solidFill",
        &[
            "scrgbClr",
            "srgbClr",
            "hslClr",
            "sysClr",
            "schemeClr",
            "prstClr",
        ],
    ),
    ("schemeClr", &["tint", "shade", "alpha", "lumMod", "lumOff"]),
    ("externalData", &["autoUpdate"]),
];

fn assert_schema_order(xml: &[u8]) {
    use quick_xml::Reader;
    use quick_xml::events::Event;

    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut stack: Vec<(String, usize)> = Vec::new();
    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .expect("the generated part is well-formed XML");
        let (name, opens) = match &event {
            Event::Eof => break,
            Event::Start(element) => (element.local_name(), true),
            Event::Empty(element) => (element.local_name(), false),
            Event::End(_) => {
                stack.pop();
                buffer.clear();
                continue;
            }
            _ => {
                buffer.clear();
                continue;
            }
        };
        let name = String::from_utf8(name.as_ref().to_vec()).expect("an ASCII local name");
        if let Some((parent, highest)) = stack.last_mut() {
            let sequence = SCHEMA_ORDER
                .iter()
                .find(|(ct, _)| ct == parent)
                .unwrap_or_else(|| {
                    panic!(
                        "the writer emitted a child of <{parent}>, which SCHEMA_ORDER does not \
                         describe; add its ECMA-376 sequence rather than leaving the guard blind"
                    )
                })
                .1;
            let position = sequence.iter().position(|child| *child == name);
            let position = position
                .unwrap_or_else(|| panic!("<{name}> is not a child <{parent}> admits in ECMA-376"));
            assert!(
                position >= *highest,
                "<{name}> is out of sequence inside <{parent}>: it belongs at position \
                 {position} and a sibling at {highest} was already written. Word repairs an \
                 out-of-order chart part by discarding the chart."
            );
            *highest = position;
        }
        if opens {
            stack.push((name, 0));
        }
    }
}

#[test]
fn every_generated_chart_part_is_in_ecma_376_child_order() {
    let families = [
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
        ChartGroupKind::Line {
            grouping: Grouping::Standard,
            marker: true,
        },
        ChartGroupKind::Area {
            grouping: Grouping::Stacked,
        },
        ChartGroupKind::Pie {
            first_slice_angle: 90,
        },
        ChartGroupKind::Doughnut {
            first_slice_angle: 0,
            hole_size: 75,
        },
        ChartGroupKind::Scatter {
            style: ScatterStyle::LineMarker,
        },
    ];
    for group in families {
        let mut chart = projection(id(3), group);
        chart.title = Some(ChartTitle {
            font: None,
            retained: Default::default(),
            text: Some(ChartText {
                text: "Revenue".to_owned(),
                formula: None,
            }),
            overlay: false,
        });
        chart.auto_title_deleted = false;
        let series = &mut chart.plot_area.groups[0].series[0];
        series.fill = Some(Color::Rgb(RgbColor {
            r: 0x33,
            g: 0x55,
            b: 0xC4,
        }));
        series.line = Some(ChartLine {
            dash: None,
            color: Some(Color::Theme(ThemeColor {
                slot: ThemeColorRef::Accent1,
                theme_tint: Some(0x7F),
                theme_shade: None,
            })),
            width_emu: Some(12_700),
            no_fill: false,
        });
        series.data_labels = Some(DataLabels {
            show_value: true,
            show_category_name: true,
            show_series_name: false,
            show_percent: false,
            position: Some(DataLabelPosition::Center),
        });
        series.values.number_format = Some("0.00".to_owned());
        series.values.formula = Some("Sheet1!$B$2:$B$5".to_owned());
        if let Some(categories) = series.categories.as_mut() {
            categories.formula = Some("Sheet1!$A$2:$A$5".to_owned());
        }
        for axis in &mut chart.plot_area.axes {
            axis.minimum = Some("0".to_owned());
            axis.maximum = Some("9".to_owned());
            axis.number_format = Some("General".to_owned());
            axis.minor_gridlines = true;
        }
        chart.external_data = None;

        let written =
            write_document(&document_with(chart), &BTreeMap::new()).expect("the document writes");
        let mut package =
            DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");
        let part = package.read_part(CHART_PART).expect("the chart part reads");
        assert_schema_order(&part);
    }
}

fn zip_package(parts: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .last_modified_time(zip::DateTime::default());
    for (name, bytes) in parts {
        writer.start_file(*name, options).expect("a zip entry");
        writer.write_all(bytes).expect("zip bytes");
    }
    writer.finish().expect("the zip finishes").into_inner()
}

#[test]
fn the_drawings_relationship_id_resolves_through_opc_to_the_generated_chart_part() {
    let document = document_with(projection(
        id(3),
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
    ));
    let written = write_document(&document, &BTreeMap::new()).expect("the document writes");
    let mut package =
        DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");

    let body = package
        .read_part("word/document.xml")
        .expect("the main document part reads");
    let referenced = chart_reference_ids(&body);
    assert_eq!(
        referenced.len(),
        1,
        "link 1: the body must carry exactly one `c:chart r:id`, got {referenced:?}"
    );
    let rel_id = &referenced[0];

    let resolved = package
        .main_document_relationships()
        .iter()
        .find(|rel| &rel.id == rel_id)
        .unwrap_or_else(|| {
            panic!(
                "link 2: the body references {rel_id}, which `document.xml.rels` does not \
                 declare — a dangling relationship is exactly what this guards"
            )
        })
        .clone();
    assert_eq!(
        resolved.relationship_type, CHART_REL_TYPE,
        "link 2: the relationship must be a chart relationship"
    );
    let part_name = resolved
        .resolved_part
        .clone()
        .expect("link 2: the chart relationship's target must resolve inside the package");
    assert_eq!(
        part_name, CHART_PART,
        "link 2: the relationship must resolve to the part name the model named, so the \
         part this export wrote and the part the body points at cannot disagree"
    );

    let part = package
        .read_part(&part_name)
        .unwrap_or_else(|_| panic!("link 3: {part_name} must be in the package"));
    assert!(
        String::from_utf8_lossy(&part).starts_with("<c:chartSpace"),
        "link 3: the resolved part must be a chart space"
    );

    assert_eq!(
        package.content_type(&part_name),
        Some(CHART_CT),
        "link 4: without the Override the part falls through the `.xml` Default to \
         application/xml and Word refuses the package"
    );

    let own = package
        .part_relationships(&part_name)
        .expect("the chart part's relationships resolve");
    assert_eq!(
        own.len(),
        1,
        "link 5: one workbook relationship, got {own:?}"
    );
    assert_eq!(own[0].relationship_type, PACKAGE_REL_TYPE, "link 5");
    let workbook = own[0]
        .resolved_part
        .clone()
        .expect("link 5: the workbook relationship must resolve inside the package");
    assert!(
        package.read_part(&workbook).is_ok(),
        "link 5: {workbook} is named and not in the package"
    );
}

fn chart_reference_ids(body: &[u8]) -> Vec<String> {
    use quick_xml::Reader;
    use quick_xml::events::Event;

    let mut reader = Reader::from_reader(body);
    let mut buffer = Vec::new();
    let mut ids = Vec::new();
    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .expect("the written body is well-formed XML");
        match &event {
            Event::Eof => break,
            Event::Start(element) | Event::Empty(element)
                if element.local_name().as_ref() == b"chart" =>
            {
                for attribute in element.attributes() {
                    let attribute = attribute.expect("a well-formed attribute");
                    if attribute.key.as_ref() == b"r:id" {
                        ids.push(
                            String::from_utf8(attribute.value.to_vec()).expect("an ASCII r:id"),
                        );
                    }
                }
            }
            _ => {}
        }
        buffer.clear();
    }
    ids
}

#[test]
fn a_chart_part_the_package_will_not_contain_leaves_no_reference_behind() {
    let bar = ChartGroupKind::Bar {
        direction: BarDirection::Column,
        grouping: BarGrouping::Clustered,
        gap_width: 150,
        overlap: -27,
    };
    let mut partial = projection(id(3), bar);
    partial.coverage = ChartCoverage::Partial;
    assert!(
        !partial.coverage.permits_regeneration(),
        "the coverage gate under test must actually refuse"
    );
    let unprojected = Document::new(
        id(1),
        vec![BlockNode::Paragraph(Paragraph {
            id: id(2),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::EmbeddedObject(Box::new(chart_object(id(3))))],
        })],
        Definitions::default(),
    )
    .expect("a chart object with no projection is a valid document");
    assert!(
        unprojected.definitions().charts.is_empty(),
        "the second route is a chart OBJECT with no projection behind it"
    );

    for (case, document) in [
        ("a partial projection", document_with(partial)),
        ("an unprojected chart object", unprojected),
    ] {
        let export =
            export_document(&document, &BTreeMap::new()).expect("the document still writes");
        let mut package =
            DocxPackage::open(&export.bytes, PackageLimits::default()).expect("the package opens");

        assert!(
            package.read_part(CHART_PART).is_err(),
            "{case}: no part can be written, and this case is only interesting because of that"
        );
        assert!(
            !package
                .main_document_relationships()
                .iter()
                .any(|rel| rel.relationship_type == CHART_REL_TYPE),
            "{case}: a relationship whose target is not in the package is the corruption \
             this guards"
        );
        assert_eq!(
            chart_reference_ids(
                &package
                    .read_part("word/document.xml")
                    .expect("the main document part reads")
            ),
            Vec::<String>::new(),
            "{case}: the body must not carry a `c:chart r:id` whose relationship was dropped"
        );
        let ids: Vec<&str> = export
            .report
            .entries
            .iter()
            .map(|entry| entry.feature.as_str())
            .collect();
        assert!(
            ids.contains(&"docx.export.embedded_object.missing_part"),
            "{case}: dropping the object must be reported: {ids:?}"
        );
        let import = reopen(&export.bytes);
        assert!(
            !import.document.body().iter().any(|block| matches!(
                block,
                BlockNode::Paragraph(paragraph)
                    if paragraph
                        .inlines
                        .iter()
                        .any(|inline| matches!(inline, InlineNode::EmbeddedObject(_)))
            )),
            "{case}: the reopened document must hold no embedded object at all"
        );
    }
}

#[test]
fn an_orphan_projection_writes_no_part_and_the_package_still_reopens() {
    let mut document = document_with(projection(
        id(3),
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
    ));
    document.body_mut().push(BlockNode::Paragraph(Paragraph {
        id: id(9),
        properties: ParagraphProperties::default().into(),
        inlines: Vec::new(),
    }));
    document
        .body_mut()
        .retain(|block| !matches!(block, BlockNode::Paragraph(paragraph) if paragraph.id == id(2)));
    assert_eq!(
        document.definitions().charts.len(),
        1,
        "the orphan is the state under test: if the removal evicted it this proves nothing"
    );
    document
        .validate()
        .expect("an orphan projection must not invalidate the document");

    let export =
        export_document(&document, &BTreeMap::new()).expect("a document with an orphan writes");
    let package =
        DocxPackage::open(&export.bytes, PackageLimits::default()).expect("the package opens");
    let chart_parts: Vec<&str> = package
        .entries()
        .iter()
        .map(|entry| entry.part_name.as_str())
        .filter(|name| name.starts_with("word/charts/"))
        .collect();
    assert_eq!(
        chart_parts,
        Vec::<&str>::new(),
        "an orphan projection must not produce a part nothing references"
    );
    assert_ne!(
        package.content_type(CHART_PART),
        Some(CHART_CT),
        "nor a content-type override for a part that is not there"
    );
    assert!(
        !package
            .main_document_relationships()
            .iter()
            .any(|rel| rel.relationship_type == CHART_REL_TYPE),
        "nor a chart relationship"
    );
    let import = reopen(&export.bytes);
    assert!(
        import.document.definitions().charts.is_empty(),
        "the orphan does not survive a save: it is a stale read index, and reopening \
         rebuilds the index from the parts that are actually there"
    );
}

#[test]
fn the_embedded_workbook_holds_the_chart_data_in_words_layout() {
    let chart = projection(
        id(3),
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
    );
    let written =
        write_document(&document_with(chart), &BTreeMap::new()).expect("the document writes");
    let after = reopened_projection(&reopen(&written));
    let mut package =
        DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");
    let workbook = package
        .read_part(&after.external_data.expect("a workbook").part_name)
        .expect("the workbook reads");
    assert_eq!(
        workbook_cells(&workbook),
        [
            ("B1", "Series 1"),
            ("A2", "1st Qtr"),
            ("B2", "4.3"),
            ("A3", "2nd Qtr"),
            ("B3", "2.5"),
            ("A4", "3rd Qtr"),
            ("B4", "3.50"),
            ("A5", "4th Qtr"),
            ("B5", "4.5"),
        ]
        .map(|(r, t)| (r.to_owned(), t.to_owned()))
        .to_vec()
    );
}

#[test]
fn an_edited_imported_chart_is_regenerated_and_supersedes_its_source_bytes() {
    let content_types = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="xlsx" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/></Types>"#;
    let document = br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><w:body><w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="304800"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rId5"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p></w:body></w:document>"#;
    let doc_rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="charts/chart1.xml"/></Relationships>"#;
    let chart = br#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:chart><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/><c:ser><c:idx val="0"/><c:order val="0"/><c:val><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>4.30</c:v></c:pt></c:numLit></c:val></c:ser><c:gapWidth val="150"/><c:overlap val="-27"/><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx></c:plotArea></c:chart><c:externalData r:id="rId1"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"#;
    let chart_rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/package" Target="../embeddings/Microsoft_Excel_Worksheet.xlsx"/></Relationships>"#;
    let old_workbook = b"PK-the-producer's-workbook-with-a-secret-second-sheet";
    let source = zip_package(&[
        ("[Content_Types].xml", content_types.as_slice()),
        ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.as_slice()),
        ("word/document.xml", document.as_slice()),
        ("word/_rels/document.xml.rels", doc_rels.as_slice()),
        ("word/charts/chart1.xml", chart.as_slice()),
        ("word/charts/_rels/chart1.xml.rels", chart_rels.as_slice()),
        ("word/embeddings/Microsoft_Excel_Worksheet.xlsx", old_workbook.as_slice()),
    ]);
    let mut source_package =
        DocxPackage::open(&source, PackageLimits::default()).expect("the source package opens");
    let mut import = import_package(
        &mut source_package,
        ImportConfig {
            mode: ImportMode::Retention,
            ..ImportConfig::default()
        },
    )
    .expect("the source package imports");
    let (chart_id, mut edited) = import
        .document
        .definitions()
        .charts
        .iter()
        .map(|(id, chart)| (*id, chart.clone()))
        .next()
        .expect("the fixture projects");
    assert_eq!(
        edited.coverage,
        ChartCoverage::Complete,
        "the fixture must be editable"
    );
    assert!(
        edited.external_data.is_some(),
        "the fixture must name its workbook"
    );
    edited.plot_area.groups[0].series[0].values = numbers(&["9.75"]);
    edited.dirty = true;
    let mut definitions = import.document.definitions().clone();
    definitions.charts.insert(chart_id, edited);
    import.document = Document::new(
        import.document.id(),
        import.document.body().to_vec(),
        definitions,
    )
    .expect("the edited document is valid");

    let export = misty_office::docs::export::export_document_with_retained_parts(
        &import.document,
        &BTreeMap::new(),
        &import.retained_parts,
    )
    .expect("the edited document writes");
    let written = export.bytes;

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&written)).expect("a ZIP");
    let mut names: Vec<String> = (0..archive.len())
        .map(|i| {
            archive
                .by_index(i)
                .expect("an entry")
                .name()
                .unwrap()
                .into_owned()
        })
        .collect();
    let total = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), total, "a part was written twice: {names:?}");
    let mut package =
        DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");
    let manifest = String::from_utf8(package.read_part("[Content_Types].xml").expect("manifest"))
        .expect("UTF-8");
    assert_eq!(
        manifest
            .matches(r#"PartName="/word/charts/chart1.xml""#)
            .count(),
        1,
        "the chart part is declared twice: {manifest}"
    );

    let chart_xml = String::from_utf8(package.read_part("word/charts/chart1.xml").expect("chart"))
        .expect("UTF-8");
    assert_ne!(
        chart_xml.as_bytes(),
        chart.as_slice(),
        "the source bytes won over the edit"
    );
    assert!(
        chart_xml.contains("<c:v>9.75</c:v>"),
        "the edit is not in the part: {chart_xml}"
    );
    assert!(
        chart_xml.contains("Sheet1!$B$2:$B$2"),
        "the series is not bound to the workbook"
    );
    let workbook = package
        .read_part("word/embeddings/Microsoft_Excel_Worksheet.xlsx")
        .expect("the workbook is still at its name");
    assert_ne!(
        workbook.as_slice(),
        old_workbook.as_slice(),
        "the stale workbook survived"
    );
    assert!(workbook_cells(&workbook).contains(&("B2".to_owned(), "9.75".to_owned())));
    assert!(
        export
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "docx.export.chart.workbook_replaced"),
        "replacing the producer's workbook must be reported, not silent"
    );

    let reopened = reopened_projection(&reopen(&written));
    assert_eq!(
        reopened.plot_area.groups[0].series[0].values.points,
        vec![(0, ChartValue::Number("9.75".to_owned()))]
    );
}

const WORD_DEFAULT_CHART: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:c16r2="http://schemas.microsoft.com/office/drawing/2015/06/chart" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:c14="http://schemas.microsoft.com/office/drawing/2007/8/2/chart"><c:date1904 val="0"/><c:lang val="en-US"/><c:roundedCorners val="0"/><mc:AlternateContent><mc:Choice Requires="c14"><c14:style val="102"/></mc:Choice><mc:Fallback><c:style val="2"/></mc:Fallback></mc:AlternateContent><c:chart><c:autoTitleDeleted val="0"/><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>Series 1</c:v></c:pt></c:strCache></c:strRef></c:tx><c:spPr><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr><c:invertIfNegative val="0"/><c:cat><c:strRef><c:f>Sheet1!$A$2:$A$3</c:f><c:strCache><c:ptCount val="2"/><c:pt idx="0"><c:v>Category 1</c:v></c:pt><c:pt idx="1"><c:v>Category 2</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="2"/><c:pt idx="0"><c:v>4.3</c:v></c:pt><c:pt idx="1"><c:v>2.5</c:v></c:pt></c:numCache></c:numRef></c:val><c:extLst><c:ext uri="{C3380CC4-5D6E-409C-BE32-E72D297353CC}" xmlns:c16="http://schemas.microsoft.com/office/drawing/2014/chart"><c16:uniqueId val="{00000000-0001-0000-0000-000000000000}"/></c:ext></c:extLst></c:ser><c:dLbls><c:showLegendKey val="0"/><c:showVal val="0"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls><c:gapWidth val="219"/><c:overlap val="-27"/><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:spPr><a:noFill/><a:ln w="9525" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="tx1"><a:lumMod val="15000"/><a:lumOff val="85000"/></a:schemeClr></a:solidFill><a:round/></a:ln><a:effectLst/></c:spPr><c:txPr><a:bodyPr rot="-60000000" spcFirstLastPara="1" vertOverflow="ellipsis" vert="horz" wrap="square" anchor="ctr" anchorCtr="1"/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="900" b="0" i="0" u="none" strike="noStrike" kern="1200" baseline="0"><a:solidFill><a:schemeClr val="tx1"><a:lumMod val="65000"/><a:lumOff val="35000"/></a:schemeClr></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr><c:crossAx val="2"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/><c:noMultiLvlLbl val="0"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:majorGridlines><c:spPr><a:ln w="9525" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="tx1"><a:lumMod val="15000"/><a:lumOff val="85000"/></a:schemeClr></a:solidFill><a:round/></a:ln><a:effectLst/></c:spPr></c:majorGridlines><c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="900"/></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr><c:crossAx val="1"/><c:crosses val="autoZero"/><c:crossBetween val="between"/></c:valAx><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr></c:plotArea><c:legend><c:legendPos val="b"/><c:overlay val="0"/><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="900"/></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr></c:legend><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr/></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr></c:chartSpace>"#;

const CONTAINER_ORDER: &[(&str, &[&str])] = &[
    (
        "chartSpace",
        &[
            "date1904",
            "lang",
            "roundedCorners",
            "AlternateContent",
            "style",
            "clrMapOvr",
            "pivotSource",
            "protection",
            "chart",
            "spPr",
            "txPr",
            "externalData",
            "printSettings",
            "userShapes",
            "extLst",
        ],
    ),
    (
        "chart",
        &[
            "title",
            "autoTitleDeleted",
            "pivotFmts",
            "view3D",
            "floor",
            "sideWall",
            "backWall",
            "plotArea",
            "legend",
            "plotVisOnly",
            "dispBlanksAs",
            "showDLblsOverMax",
            "extLst",
        ],
    ),
    (
        "plotArea",
        &[
            "layout",
            "barChart",
            "lineChart",
            "areaChart",
            "pieChart",
            "doughnutChart",
            "scatterChart",
            "catAx",
            "valAx",
            "dateAx",
            "dTable",
            "spPr",
            "extLst",
        ],
    ),
    (
        "title",
        &["tx", "layout", "overlay", "spPr", "txPr", "extLst"],
    ),
    (
        "ser",
        &[
            "idx",
            "order",
            "tx",
            "spPr",
            "marker",
            "explosion",
            "invertIfNegative",
            "pictureOptions",
            "dPt",
            "dLbls",
            "trendline",
            "errBars",
            "cat",
            "xVal",
            "val",
            "yVal",
            "shape",
            "smooth",
            "extLst",
        ],
    ),
    (
        "trendline",
        &[
            "name",
            "spPr",
            "trendlineType",
            "order",
            "period",
            "forward",
            "backward",
            "intercept",
            "dispRSqr",
            "dispEq",
            "trendlineLbl",
            "extLst",
        ],
    ),
    (
        "errBars",
        &[
            "errDir",
            "errBarType",
            "errValType",
            "noEndCap",
            "plus",
            "minus",
            "val",
            "spPr",
            "extLst",
        ],
    ),
    (
        "barChart",
        &[
            "barDir",
            "grouping",
            "varyColors",
            "ser",
            "dLbls",
            "gapWidth",
            "overlap",
            "serLines",
            "axId",
            "extLst",
        ],
    ),
    (
        "catAx",
        &[
            "axId",
            "scaling",
            "delete",
            "axPos",
            "majorGridlines",
            "minorGridlines",
            "title",
            "numFmt",
            "majorTickMark",
            "minorTickMark",
            "tickLblPos",
            "spPr",
            "txPr",
            "crossAx",
            "crosses",
            "crossesAt",
            "auto",
            "lblAlgn",
            "lblOffset",
            "tickLblSkip",
            "tickMarkSkip",
            "noMultiLvlLbl",
            "extLst",
        ],
    ),
    (
        "valAx",
        &[
            "axId",
            "scaling",
            "delete",
            "axPos",
            "majorGridlines",
            "minorGridlines",
            "title",
            "numFmt",
            "majorTickMark",
            "minorTickMark",
            "tickLblPos",
            "spPr",
            "txPr",
            "crossAx",
            "crosses",
            "crossesAt",
            "crossBetween",
            "majorUnit",
            "minorUnit",
            "dispUnits",
            "extLst",
        ],
    ),
    (
        "legend",
        &[
            "legendPos",
            "legendEntry",
            "layout",
            "overlay",
            "spPr",
            "txPr",
            "extLst",
        ],
    ),
];

fn assert_containers_in_order(xml: &[u8]) {
    use quick_xml::Reader;
    use quick_xml::events::Event;
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut stack: Vec<(String, usize)> = Vec::new();
    loop {
        let event = reader.read_event_into(&mut buffer).expect("well-formed");
        let (name, opens) = match &event {
            Event::Eof => break,
            Event::Start(element) => (element.local_name(), true),
            Event::Empty(element) => (element.local_name(), false),
            Event::End(_) => {
                stack.pop();
                buffer.clear();
                continue;
            }
            _ => {
                buffer.clear();
                continue;
            }
        };
        let name = String::from_utf8(name.as_ref().to_vec()).expect("ASCII");
        if let Some((parent, highest)) = stack.last_mut()
            && let Some((_, sequence)) = CONTAINER_ORDER.iter().find(|(ct, _)| ct == parent)
        {
            let position = sequence
                .iter()
                .position(|child| *child == name)
                .unwrap_or_else(|| panic!("<{name}> is not a child <{parent}> admits"));
            assert!(
                position >= *highest,
                "<{name}> is out of sequence inside <{parent}>"
            );
            *highest = position;
        }
        if opens {
            stack.push((name, 0));
        }
        buffer.clear();
    }
}

fn word_package(chart: &str) -> Vec<u8> {
    let content_types = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/></Types>"#;
    let document = br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><w:body><w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="304800"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rId5"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p></w:body></w:document>"#;
    let doc_rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="charts/chart1.xml"/></Relationships>"#;
    zip_package(&[
        ("[Content_Types].xml", content_types.as_slice()),
        ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.as_slice()),
        ("word/document.xml", document.as_slice()),
        ("word/_rels/document.xml.rels", doc_rels.as_slice()),
        ("word/charts/chart1.xml", chart.as_bytes()),
    ])
}

fn edit_and_save(package: &[u8], edit: impl FnOnce(&mut Chart)) -> (String, Chart) {
    let mut source = DocxPackage::open(package, PackageLimits::default()).expect("opens");
    let mut import = import_package(
        &mut source,
        ImportConfig {
            mode: ImportMode::Retention,
            ..ImportConfig::default()
        },
    )
    .expect("imports");
    let (chart_id, mut chart) = import
        .document
        .definitions()
        .charts
        .iter()
        .map(|(id, chart)| (*id, chart.clone()))
        .next()
        .expect("the chart projects");
    edit(&mut chart);
    chart.dirty = true;
    let mut definitions = import.document.definitions().clone();
    definitions.charts.insert(chart_id, chart);
    import.document = Document::new(
        import.document.id(),
        import.document.body().to_vec(),
        definitions,
    )
    .expect("valid");
    let written = write_document_with_retained_parts(
        &import.document,
        &BTreeMap::new(),
        &import.retained_parts,
    )
    .expect("writes");
    let mut package = DocxPackage::open(&written, PackageLimits::default()).expect("reopens");
    let xml = String::from_utf8(package.read_part("word/charts/chart1.xml").expect("chart"))
        .expect("UTF-8");
    (xml, reopened_projection(&reopen(&written)))
}

#[test]
fn an_edited_word_chart_keeps_its_formatting_in_schema_order() {
    let (xml, reopened) = edit_and_save(&word_package(WORD_DEFAULT_CHART), |chart| {
        let series = &mut chart.plot_area.groups[0].series[0];
        series.values = numbers(&["9.75", "1.5"]);
    });
    assert!(
        xml.contains("<c:v>9.75</c:v>"),
        "the edit is not in the part"
    );
    for kept in [
        r#"<c:lang val="en-US"/>"#,
        r#"<c14:style val="102"/>"#,
        r#"xmlns:c14="#,
        r#"<c:crosses val="autoZero"/>"#,
        r#"<c:lblAlgn val="ctr"/>"#,
        r#"<c:crossBetween val="between"/>"#,
        r#"sz="900""#,
        r#"<a:lumMod val="15000"/>"#,
        r#"<a:effectLst/>"#,
    ] {
        assert!(xml.contains(kept), "{kept} was lost on save:\n{xml}");
    }
    assert_containers_in_order(xml.as_bytes());
    assert_eq!(
        reopened.coverage,
        ChartCoverage::Complete,
        "it must reopen editable"
    );
    assert_eq!(
        reopened.plot_area.groups[0].series[0].values.points[0].1,
        ChartValue::Number("9.75".to_owned())
    );
    assert!(
        reopened.plot_area.axes[0]
            .retained
            .iter()
            .any(|fragment| fragment.name == "txPr" && fragment.xml.contains(r#"sz="900""#)),
        "the axis text formatting must survive a SECOND round trip too"
    );
}

#[test]
fn turning_gridlines_off_removes_the_carried_gridlines() {
    let (xml, reopened) = edit_and_save(&word_package(WORD_DEFAULT_CHART), |chart| {
        chart.plot_area.axes[1].major_gridlines = false;
    });
    assert!(
        !xml.contains("majorGridlines"),
        "the carried gridlines survived:\n{xml}"
    );
    assert!(!reopened.plot_area.axes[1].major_gridlines);
}

#[test]
fn a_malformed_carried_fragment_is_dropped_and_reported() {
    let mut chart = projection(
        id(3),
        ChartGroupKind::Bar {
            direction: BarDirection::Column,
            grouping: BarGrouping::Clustered,
            gap_width: 150,
            overlap: -27,
        },
    );
    chart.plot_area.axes[0].retained = vec![
        misty_office::docs::model::v1::ChartXml {
            name: "crosses".to_owned(),
            xml: r#"<c:crosses val="autoZero"/></c:catAx><c:evil/>"#.to_owned(),
        },
        misty_office::docs::model::v1::ChartXml {
            name: "lblAlgn".to_owned(),
            xml: r#"<c:lblAlgn val="ctr"/>"#.to_owned(),
        },
    ];
    let export = export_document(&document_with(chart), &BTreeMap::new()).expect("writes");
    let mut package = DocxPackage::open(&export.bytes, PackageLimits::default()).expect("opens");
    let xml = String::from_utf8(package.read_part(CHART_PART).expect("chart")).expect("UTF-8");
    assert!(
        !xml.contains("evil"),
        "an injected element reached the part"
    );
    assert!(
        xml.contains(r#"<c:lblAlgn val="ctr"/>"#),
        "the good fragment was lost"
    );
    assert_containers_in_order(xml.as_bytes());
    assert!(
        export
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "docx.export.chart.fragment_dropped"),
        "the dropped fragment was not reported"
    );
}

fn full_font(size: u32, face: &str) -> ChartFont {
    ChartFont {
        typeface: Some(face.to_owned()),
        size: Some(size),
        bold: Some(true),
        italic: Some(false),
        color: Some(Color::Theme(ThemeColor {
            slot: ThemeColorRef::Accent2,
            theme_tint: None,
            theme_shade: None,
        })),
    }
}

fn dashed(dash: DashStyle) -> ChartLine {
    ChartLine {
        color: Some(Color::Rgb(RgbColor {
            r: 0xC0,
            g: 0x50,
            b: 0x4D,
        })),
        width_emu: Some(19_050),
        no_fill: false,
        dash: Some(dash),
    }
}

fn formatted(group: ChartGroupKind) -> Chart {
    let mut chart = projection(id(3), group);
    chart.font = Some(ChartFont {
        size: Some(1_000),
        typeface: Some("Georgia".to_owned()),
        ..ChartFont::default()
    });
    chart.title = Some(ChartTitle {
        text: Some(ChartText {
            text: "Revenue".to_owned(),
            formula: None,
        }),
        overlay: false,
        font: Some(full_font(1_800, "Cambria")),
        retained: Vec::new(),
    });
    chart.auto_title_deleted = false;
    if let Some(legend) = chart.legend.as_mut() {
        legend.font = Some(ChartFont {
            italic: Some(true),
            size: Some(800),
            ..ChartFont::default()
        });
    }
    if let [category, value] = chart.plot_area.axes.as_mut_slice() {
        category.font = Some(full_font(900, "Arial"));
        category.title = Some(ChartTitle {
            text: None,
            overlay: false,
            font: Some(ChartFont {
                size: Some(1_100),
                ..ChartFont::default()
            }),
            retained: Vec::new(),
        });
        value.font = Some(ChartFont {
            color: Some(Color::Rgb(RgbColor {
                r: 0x40,
                g: 0x40,
                b: 0x40,
            })),
            ..ChartFont::default()
        });
        value.title = Some(ChartTitle {
            text: Some(ChartText {
                text: "Units".to_owned(),
                formula: None,
            }),
            overlay: false,
            font: Some(full_font(1_000, "Calibri")),
            retained: Vec::new(),
        });
    }
    let series = &mut chart.plot_area.groups[0].series[0];
    series.line = Some(dashed(DashStyle::Dash));
    series.trendlines = vec![Trendline {
        name: Some("Trend".to_owned()),
        kind: TrendlineKind::Polynomial,
        order: Some(2),
        forward: Some("1.5".to_owned()),
        display_equation: true,
        line: Some(dashed(DashStyle::SystemDot)),
        ..Trendline::default()
    }];
    series.error_bars = vec![ErrorBars {
        direction: Some(ErrorBarDirection::Y),
        bar_type: ErrorBarType::Both,
        value_type: ErrorValueType::Custom,
        plus: Some(numbers(&["0.5", "0.25", "0.75", "1"])),
        minus: Some(numbers(&["0.1", "0.2", "0.3", "0.4"])),
        no_end_cap: true,
        line: Some(dashed(DashStyle::LargeDashDot)),
        ..ErrorBars::default()
    }];
    chart
}

fn bar() -> ChartGroupKind {
    ChartGroupKind::Bar {
        direction: BarDirection::Column,
        grouping: BarGrouping::Clustered,
        gap_width: 150,
        overlap: -27,
    }
}

fn write_part(chart: Chart) -> (String, misty_office::docs::export::CompatibilityReport) {
    let export = export_document(&document_with(chart), &BTreeMap::new()).expect("writes");
    let mut package = DocxPackage::open(&export.bytes, PackageLimits::default()).expect("opens");
    let xml = String::from_utf8(package.read_part(CHART_PART).expect("chart")).expect("UTF-8");
    (xml, export.report)
}

fn section<'a>(xml: &'a str, open: &str, close: &str) -> &'a str {
    let start = xml
        .find(&format!("<{open}"))
        .unwrap_or_else(|| panic!("no <{open}> in:\n{xml}"));
    let rest = &xml[start..];
    let end = rest
        .find(&format!("</{close}>"))
        .unwrap_or_else(|| panic!("no </{close}> after <{open}>"));
    &rest[..end + close.len() + 3]
}

#[test]
fn chart_formatting_is_written_in_ecma_376_order() {
    for group in [
        bar(),
        ChartGroupKind::Line {
            grouping: Grouping::Standard,
            marker: true,
        },
        ChartGroupKind::Scatter {
            style: ScatterStyle::LineMarker,
        },
    ] {
        let (xml, report) = write_part(formatted(group));
        assert_schema_order(xml.as_bytes());
        assert_containers_in_order(xml.as_bytes());
        assert!(
            !report
                .entries
                .iter()
                .any(|entry| entry.feature.starts_with("docx.export.chart")),
            "nothing was dropped, so nothing may be reported: {:?}",
            report.entries
        );

        let tail = &xml[xml.find("</c:chart>").expect("chart closes")..];
        assert!(
            tail.contains(
                r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="1000"><a:latin typeface="Georgia"/></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr>"#
            ),
            "the chart-space font is not written:\n{tail}"
        );

        let title = section(&xml, "c:title>", "c:title");
        let rich_font = r#"sz="1800" b="1" i="0"><a:solidFill><a:schemeClr val="accent2"/></a:solidFill><a:latin typeface="Cambria"/>"#;
        assert!(
            title.contains(&format!("<a:pPr><a:defRPr {rich_font}</a:defRPr></a:pPr>")),
            "the title's paragraph default font is missing:\n{title}"
        );
        assert!(
            title.contains(&format!(
                "<a:r><a:rPr {rich_font}</a:rPr><a:t>Revenue</a:t>"
            )),
            "the title's run font is missing:\n{title}"
        );
        assert!(
            !title.contains("<c:txPr>"),
            "a title whose font is in its rich body must not repeat it:\n{title}"
        );

        let legend = section(&xml, "c:legend>", "c:legend");
        assert!(
            legend.contains(r#"<a:defRPr sz="800" i="1"/>"#),
            "the legend font is missing:\n{legend}"
        );

        let category = section(&xml, "c:catAx>", "c:catAx");
        let category_title = section(category, "c:title>", "c:title");
        assert!(
            !category_title.contains("<c:tx>"),
            "an automatic title has no text"
        );
        assert!(
            category_title
                .contains(r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="1100"/>"#),
            "an automatic title's font must go in its c:txPr:\n{category_title}"
        );
        let after_title = &category[category.find("</c:title>").expect("title")..];
        assert!(
            after_title.contains(
                r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="900" b="1" i="0"><a:solidFill><a:schemeClr val="accent2"/></a:solidFill><a:latin typeface="Arial"/></a:defRPr>"#
            ),
            "the category tick-label font is missing:\n{category}"
        );

        let value = section(&xml, "c:valAx>", "c:valAx");
        let value_title = section(value, "c:title>", "c:title");
        assert!(
            value_title.contains(r#"<a:bodyPr rot="-5400000" vert="horz"/>"#),
            "a left axis title must be rotated:\n{value_title}"
        );
        assert!(value_title.contains("<a:t>Units</a:t>"));
        assert!(
            value.contains(
                r#"<a:defRPr><a:solidFill><a:srgbClr val="404040"/></a:solidFill></a:defRPr>"#
            ),
            "the value tick-label colour is missing:\n{value}"
        );

        let series = section(&xml, "c:ser>", "c:ser");
        assert!(
            series.contains(
                r#"<a:ln w="19050"><a:solidFill><a:srgbClr val="C0504D"/></a:solidFill><a:prstDash val="dash"/></a:ln>"#
            ),
            "the series dash is not after its fill:\n{series}"
        );
        let trendline = section(series, "c:trendline>", "c:trendline");
        for expected in [
            "<c:name>Trend</c:name>",
            r#"<a:prstDash val="sysDot"/>"#,
            r#"<c:trendlineType val="poly"/><c:order val="2"/><c:forward val="1.5"/>"#,
            r#"<c:dispRSqr val="0"/><c:dispEq val="1"/><c:trendlineLbl><c:numFmt formatCode="General" sourceLinked="0"/></c:trendlineLbl>"#,
        ] {
            assert!(
                trendline.contains(expected),
                "{expected} missing:\n{trendline}"
            );
        }
        let bars = section(series, "c:errBars>", "c:errBars");
        for expected in [
            r#"<c:errDir val="y"/><c:errBarType val="both"/><c:errValType val="cust"/><c:noEndCap val="1"/>"#,
            r#"<c:plus><c:numLit><c:ptCount val="4"/><c:pt idx="0"><c:v>0.5</c:v></c:pt>"#,
            r#"<c:minus><c:numLit>"#,
            r#"<a:prstDash val="lgDashDot"/>"#,
        ] {
            assert!(bars.contains(expected), "{expected} missing:\n{bars}");
        }
    }
}

#[test]
fn chart_formatting_round_trips_through_the_reader() {
    for group in [
        bar(),
        ChartGroupKind::Scatter {
            style: ScatterStyle::LineMarker,
        },
    ] {
        let before = formatted(group);
        let import = round_trip(&document_with(before.clone()));
        let after = unbound(reopened_projection(&import));
        assert_eq!(after.coverage, ChartCoverage::Complete);
        assert_eq!(after.font, before.font, "chart-space font");
        assert_eq!(after.title, before.title, "chart title");
        assert_eq!(after.legend, before.legend, "legend");
        assert_eq!(after.plot_area.axes, before.plot_area.axes, "axes");
        assert_eq!(
            after.plot_area.groups[0].series[0], before.plot_area.groups[0].series[0],
            "series"
        );
        assert_eq!(after, before);
    }
}

#[test]
fn a_carried_text_properties_element_wins_over_the_generated_one() {
    let carried = |marker: &str| misty_office::docs::model::v1::ChartXml {
        name: "txPr".to_owned(),
        xml: format!(
            r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="{marker}"><a:ea typeface="+mn-ea"/></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr>"#
        ),
    };
    let mut chart = formatted(bar());
    chart.space_retained.push(carried("901"));
    if let Some(legend) = chart.legend.as_mut() {
        legend.retained.push(carried("902"));
    }
    chart.plot_area.axes[0].retained.push(carried("903"));
    if let Some(title) = chart.plot_area.axes[0].title.as_mut() {
        title.retained.push(carried("904"));
    }
    let (xml, report) = write_part(chart);
    assert_schema_order(xml.as_bytes());
    assert_containers_in_order(xml.as_bytes());
    assert!(report.entries.is_empty(), "{:?}", report.entries);
    for (marker, generated) in [
        ("901", r#"typeface="Georgia""#),
        ("902", r#"sz="800""#),
        ("903", r#"typeface="Arial""#),
        ("904", r#"sz="1100""#),
    ] {
        assert_eq!(
            xml.matches(&format!(r#"sz="{marker}""#)).count(),
            1,
            "the carried c:txPr {marker} must be written exactly once:\n{xml}"
        );
        assert!(
            !xml.contains(generated),
            "the generated font {generated} was written beside the carried {marker}:\n{xml}"
        );
    }
    let category = section(&xml, "c:catAx>", "c:catAx");
    assert_eq!(category.matches("<c:txPr>").count(), 2, "{category}");
    let legend = section(&xml, "c:legend>", "c:legend");
    assert_eq!(legend.matches("<c:txPr>").count(), 1, "{legend}");
}

#[test]
fn an_empty_font_writes_no_text_properties() {
    let mut chart = projection(id(3), bar());
    chart.font = Some(ChartFont::default());
    chart.plot_area.axes[0].font = Some(ChartFont::default());
    let (xml, _) = write_part(chart);
    assert!(!xml.contains("txPr"), "an empty font was written:\n{xml}");
}

#[test]
fn a_trendline_the_family_cannot_hold_is_dropped_and_reported() {
    let mut pie = projection(
        id(3),
        ChartGroupKind::Pie {
            first_slice_angle: 0,
        },
    );
    pie.plot_area.groups[0].series[0].trendlines = vec![Trendline::default()];
    pie.plot_area.groups[0].series[0].error_bars = vec![ErrorBars::default()];
    let (xml, report) = write_part(pie);
    assert!(!xml.contains("trendline"), "a pie trendline was written");
    assert!(!xml.contains("errBars"), "pie error bars were written");
    assert_schema_order(xml.as_bytes());
    for element in ["trendline", "errBars"] {
        assert!(
            report.entries.iter().any(|entry| {
                entry.feature == "docx.export.chart.fragment_dropped"
                    && entry.location.element.as_deref() == Some(element)
                    && entry.location.part_name.as_deref() == Some(CHART_PART)
            }),
            "the dropped pie {element} was not reported: {:?}",
            report.entries
        );
    }

    let mut column = projection(id(3), bar());
    column.plot_area.groups[0].series[0].error_bars = vec![
        ErrorBars {
            direction: Some(ErrorBarDirection::Y),
            ..ErrorBars::default()
        },
        ErrorBars {
            direction: Some(ErrorBarDirection::X),
            ..ErrorBars::default()
        },
    ];
    let (xml, report) = write_part(column);
    assert_eq!(
        xml.matches("<c:errBars>").count(),
        1,
        "a bar series holds one error-bar set"
    );
    assert!(
        xml.contains(r#"<c:errDir val="y"/>"#),
        "the first set must be the one kept"
    );
    assert!(
        report.entries.iter().any(|entry| {
            entry.feature == "docx.export.chart.fragment_dropped"
                && entry.location.element.as_deref() == Some("errBars")
        }),
        "the second set's loss was not reported: {:?}",
        report.entries
    );

    let mut scatter = projection(
        id(3),
        ChartGroupKind::Scatter {
            style: ScatterStyle::Marker,
        },
    );
    scatter.plot_area.groups[0].series[0].error_bars = vec![
        ErrorBars {
            direction: Some(ErrorBarDirection::X),
            ..ErrorBars::default()
        },
        ErrorBars {
            direction: Some(ErrorBarDirection::Y),
            ..ErrorBars::default()
        },
    ];
    let (xml, report) = write_part(scatter);
    assert_eq!(xml.matches("<c:errBars>").count(), 2);
    assert!(report.entries.is_empty(), "{:?}", report.entries);
}

#[test]
fn a_typed_element_supersedes_its_carried_copy() {
    let fragment = |name: &str, xml: &str| misty_office::docs::model::v1::ChartXml {
        name: name.to_owned(),
        xml: xml.to_owned(),
    };
    let legacy_trendline = r#"<c:trendline><c:trendlineType val="exp"/><c:dispRSqr val="0"/><c:dispEq val="0"/></c:trendline>"#;
    let legacy_title = r#"<c:title><c:overlay val="1"/></c:title>"#;

    let mut chart = projection(id(3), bar());
    chart.plot_area.groups[0].series[0]
        .retained
        .push(fragment("trendline", legacy_trendline));
    chart.plot_area.axes[0]
        .retained
        .push(fragment("title", legacy_title));
    let (xml, report) = write_part(chart.clone());
    assert!(
        xml.contains(legacy_trendline),
        "a carried trendline was lost"
    );
    assert!(xml.contains(legacy_title), "a carried axis title was lost");
    assert_containers_in_order(xml.as_bytes());
    assert!(report.entries.is_empty(), "{:?}", report.entries);

    chart.plot_area.groups[0].series[0].trendlines = vec![Trendline::default()];
    chart.plot_area.axes[0].title = Some(ChartTitle::default());
    let (xml, report) = write_part(chart);
    assert!(
        !xml.contains(legacy_trendline),
        "both trendlines were written"
    );
    assert!(!xml.contains(legacy_title), "both axis titles were written");
    assert_eq!(xml.matches("<c:trendline>").count(), 1);
    assert_eq!(xml.matches("<c:title>").count(), 1);
    assert_containers_in_order(xml.as_bytes());
    assert!(
        report
            .entries
            .iter()
            .any(|entry| entry.feature == "docx.export.chart.fragment_dropped"),
        "a superseded carried copy is a loss and must be reported"
    );
}

#[test]
fn a_trendline_label_follows_the_display_flags() {
    let label =
        r#"<c:trendlineLbl><c:numFmt formatCode="0.00" sourceLinked="0"/></c:trendlineLbl>"#;
    let with = |r_squared: bool| {
        let mut chart = projection(id(3), bar());
        chart.plot_area.groups[0].series[0].trendlines = vec![Trendline {
            display_r_squared: r_squared,
            retained: vec![misty_office::docs::model::v1::ChartXml {
                name: "trendlineLbl".to_owned(),
                xml: label.to_owned(),
            }],
            ..Trendline::default()
        }];
        write_part(chart).0
    };
    let off = with(false);
    assert!(
        !off.contains("trendlineLbl"),
        "a label with nothing to show:\n{off}"
    );
    let on = with(true);
    assert!(on.contains(label), "the carried label was not used:\n{on}");
    assert_eq!(on.matches("<c:trendlineLbl>").count(), 1);
    assert!(!on.contains(r#"formatCode="General""#));
    assert_schema_order(on.as_bytes());
}

#[test]
fn a_referenced_title_keeps_its_font_in_text_properties() {
    let mut chart = projection(id(3), bar());
    chart.title = Some(ChartTitle {
        text: Some(ChartText {
            text: "Revenue".to_owned(),
            formula: Some("Sheet1!$B$1".to_owned()),
        }),
        font: Some(ChartFont {
            bold: Some(true),
            ..ChartFont::default()
        }),
        ..ChartTitle::default()
    });
    chart.auto_title_deleted = false;
    let (xml, _) = write_part(chart);
    let title = section(&xml, "c:title>", "c:title");
    assert!(
        title.contains(
            r#"<c:overlay val="0"/><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr b="1"/>"#
        ),
        "{title}"
    );
    assert_schema_order(xml.as_bytes());
}

#[test]
fn custom_error_bars_and_the_generated_workbook() {
    let mut chart = projection(id(3), bar());
    chart.plot_area.groups[0].series[0].error_bars = vec![ErrorBars {
        value_type: ErrorValueType::Custom,
        plus: Some(numbers(&["1", "1", "1", "1"])),
        ..ErrorBars::default()
    }];
    let (xml, _) = write_part(chart.clone());
    assert!(xml.contains("<c:externalData"), "the chart was bound");
    assert!(
        xml.contains("<c:plus><c:numLit>"),
        "custom lengths must stay literal:\n{xml}"
    );

    let mut range = numbers(&["1", "1", "1", "1"]);
    range.formula = Some("[1]Sheet1!$D$2:$D$5".to_owned());
    chart.plot_area.groups[0].series[0].error_bars[0].plus = Some(range);
    let (xml, _) = write_part(chart);
    assert!(
        !xml.contains("<c:externalData"),
        "a chart whose error bars name a foreign workbook must not be rebound:\n{xml}"
    );
    assert!(xml.contains("<c:plus><c:numRef><c:f>[1]Sheet1!$D$2:$D$5</c:f><c:numCache>"));
}
