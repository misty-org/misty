use super::*;

fn anchor() -> NodeId {
    IdGenerator::new(1).next_id().expect("an id")
}

fn chart_space(inner: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:chart><c:plotArea><c:layout/>{inner}</c:plotArea></c:chart></c:chartSpace>"#
    )
    .into_bytes()
}

const CACHED_BAR: &str = r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/><c:order val="0"/><c:cat><c:strRef><c:f>Sheet1!$A$2:$A$3</c:f><c:strCache><c:ptCount val="2"/><c:pt idx="0"><c:v>Q1</c:v></c:pt><c:pt idx="1"><c:v>Q2</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="2"/><c:pt idx="0"><c:v>4.30</c:v></c:pt><c:pt idx="1"><c:v>2.5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart>"#;

pub(crate) const WORD_DEFAULT_CHART: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:c16r2="http://schemas.microsoft.com/office/drawing/2015/06/chart" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:c14="http://schemas.microsoft.com/office/drawing/2007/8/2/chart"><c:date1904 val="0"/><c:lang val="en-US"/><c:roundedCorners val="0"/><mc:AlternateContent><mc:Choice Requires="c14"><c14:style val="102"/></mc:Choice><mc:Fallback><c:style val="2"/></mc:Fallback></mc:AlternateContent><c:chart><c:autoTitleDeleted val="0"/><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>Series 1</c:v></c:pt></c:strCache></c:strRef></c:tx><c:spPr><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr><c:invertIfNegative val="0"/><c:cat><c:strRef><c:f>Sheet1!$A$2:$A$3</c:f><c:strCache><c:ptCount val="2"/><c:pt idx="0"><c:v>Category 1</c:v></c:pt><c:pt idx="1"><c:v>Category 2</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="2"/><c:pt idx="0"><c:v>4.3</c:v></c:pt><c:pt idx="1"><c:v>2.5</c:v></c:pt></c:numCache></c:numRef></c:val><c:extLst><c:ext uri="{C3380CC4-5D6E-409C-BE32-E72D297353CC}" xmlns:c16="http://schemas.microsoft.com/office/drawing/2014/chart"><c16:uniqueId val="{00000000-0001-0000-0000-000000000000}"/></c:ext></c:extLst></c:ser><c:dLbls><c:showLegendKey val="0"/><c:showVal val="0"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls><c:gapWidth val="219"/><c:overlap val="-27"/><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:spPr><a:noFill/><a:ln w="9525" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="tx1"><a:lumMod val="15000"/><a:lumOff val="85000"/></a:schemeClr></a:solidFill><a:round/></a:ln><a:effectLst/></c:spPr><c:txPr><a:bodyPr rot="-60000000" spcFirstLastPara="1" vertOverflow="ellipsis" vert="horz" wrap="square" anchor="ctr" anchorCtr="1"/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="900" b="0" i="0" u="none" strike="noStrike" kern="1200" baseline="0"><a:solidFill><a:schemeClr val="tx1"><a:lumMod val="65000"/><a:lumOff val="35000"/></a:schemeClr></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr><c:crossAx val="2"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/><c:noMultiLvlLbl val="0"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:majorGridlines><c:spPr><a:ln w="9525" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="tx1"><a:lumMod val="15000"/><a:lumOff val="85000"/></a:schemeClr></a:solidFill><a:round/></a:ln><a:effectLst/></c:spPr></c:majorGridlines><c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="900"/></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr><c:crossAx val="1"/><c:crosses val="autoZero"/><c:crossBetween val="between"/></c:valAx><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr></c:plotArea><c:legend><c:legendPos val="b"/><c:overlay val="0"/><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="900"/></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr></c:legend><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr/></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr><c:externalData r:id="rId3"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"#;

#[test]
fn a_default_word_chart_is_complete_and_carries_what_it_does_not_model() {
    let read = read(WORD_DEFAULT_CHART.as_bytes());
    assert_eq!(
        read.projection.as_ref().map(|chart| chart.coverage),
        Some(ChartCoverage::Complete),
        "a default Word chart must be fully carried: {:?}",
        read.unconsumed
    );
    assert!(read.unconsumed.contains("lang") && read.unconsumed.contains("ea"));
    assert!(
        !read.unconsumed.contains("txPr"),
        "a c:txPr is modelled, not an unread construct: {:?}",
        read.unconsumed
    );
    let chart = read.projection.expect("a projection");
    let tick_labels = chart.plot_area.axes[0].font.as_ref().expect("axis font");
    assert_eq!(tick_labels.size, Some(900));
    assert_eq!(tick_labels.bold, Some(false));
    assert_eq!(tick_labels.italic, Some(false));
    assert_eq!(tick_labels.typeface.as_deref(), Some("+mn-lt"));
    assert_eq!(
        tick_labels.color,
        Some(Color::Theme(ThemeColor {
            slot: ThemeColorRef::Dark1,
            theme_tint: None,
            theme_shade: None,
        }))
    );
    assert_eq!(
        chart.plot_area.axes[1].font.as_ref().and_then(|f| f.size),
        Some(900)
    );
    assert_eq!(
        chart
            .legend
            .as_ref()
            .and_then(|legend| legend.font.as_ref())
            .and_then(|f| f.size),
        Some(900)
    );
    assert_eq!(chart.font, None, "an empty defRPr");
    assert_eq!(chart.coverage, ChartCoverage::Complete);
    fn names(fragments: &[ChartXml]) -> Vec<&str> {
        fragments
            .iter()
            .map(|fragment| fragment.name.as_str())
            .collect()
    }
    assert_eq!(
        names(&chart.space_retained),
        ["lang", "AlternateContent", "spPr"]
    );
    assert_eq!(names(&chart.plot_area.retained), ["spPr"]);
    let group = &chart.plot_area.groups[0];
    assert_eq!(names(&group.retained), ["dLbls"]);
    assert_eq!(names(&group.series[0].retained), ["spPr"]);
    assert!(
        group.series[0].fill.is_some(),
        "the shadowed fill was not also parsed"
    );
    assert_eq!(
        names(&chart.plot_area.axes[0].retained),
        ["spPr", "txPr", "crosses", "auto", "lblAlgn", "lblOffset"]
    );
    assert_eq!(
        names(&chart.plot_area.axes[1].retained),
        ["majorGridlines", "spPr", "crosses", "crossBetween"]
    );
    assert!(chart.plot_area.axes[1].major_gridlines);
    assert_eq!(
        names(&chart.legend.expect("a legend").retained),
        ["spPr"],
        "a c:txPr the font fully holds is regenerated, not kept"
    );
    assert!(
        chart.plot_area.axes[0].retained[1]
            .xml
            .contains(r#"sz="900""#)
    );
    assert!(chart.namespaces.iter().any(|(prefix, _)| prefix == "c14"));
}

#[test]
fn an_unplaceable_or_relationship_bearing_element_is_still_unconsumed() {
    let foreign = WORD_DEFAULT_CHART.replace(
        "<c:plotVisOnly",
        "<c:notInTheSchema val=\"1\"/><c:plotVisOnly",
    );
    let first = read(foreign.as_bytes());
    assert!(
        first.unconsumed.contains("notInTheSchema"),
        "{:?}",
        first.unconsumed
    );
    assert_eq!(
        first.projection.expect("a projection").coverage,
        ChartCoverage::Partial
    );

    let shapes = WORD_DEFAULT_CHART.replace(
        "</c:chartSpace>",
        r#"<c:userShapes r:id="rId9"/></c:chartSpace>"#,
    );
    let second = read(shapes.as_bytes());
    assert!(
        second.unconsumed.contains("userShapes"),
        "{:?}",
        second.unconsumed
    );
}

fn read(xml: &[u8]) -> ChartRead {
    read_chart_part(xml, anchor(), &BTreeMap::new(), ImportConfig::default())
}

fn projection(xml: &[u8]) -> Chart {
    read(xml).projection.expect("a projection")
}

#[test]
fn chart_projection_reads_cached_series() {
    let chart = projection(&chart_space(CACHED_BAR));
    let group = &chart.plot_area.groups[0];
    let series = &group.series[0];
    assert_eq!(series.values.point_count, 2);
    assert_eq!(
        series.values.points,
        vec![
            (0, ChartValue::Number("4.30".to_owned())),
            (1, ChartValue::Number("2.5".to_owned())),
        ],
        "the numeric cache is the data"
    );
    assert_eq!(
        series
            .categories
            .as_ref()
            .expect("cached categories")
            .points,
        vec![
            (0, ChartValue::Text("Q1".to_owned())),
            (1, ChartValue::Text("Q2".to_owned())),
        ],
        "a string cache yields text, not numbers"
    );
    assert_eq!(
        series.values.number_format.as_deref(),
        Some("General"),
        "c:formatCode belongs to the range it formats"
    );
}

#[test]
fn a_cached_number_keeps_its_source_spelling() {
    let chart = projection(&chart_space(CACHED_BAR));
    let (_, first) = &chart.plot_area.groups[0].series[0].values.points[0];
    assert_eq!(
        first,
        &ChartValue::Number("4.30".to_owned()),
        "the trailing zero is part of the document"
    );
    assert_eq!(
        first.as_f64(),
        Some(4.3),
        "a consumer still gets the number, through the one helper that parses"
    );
    let ChartValue::Number(lexical) = first else {
        panic!("expected a cached number");
    };
    assert_eq!(lexical, "4.30");
}

#[test]
fn chart_formula_is_carried_but_never_parsed() {
    let formula = "'Sheet One'!$B$2:$B$3";
    let xml = chart_space(&CACHED_BAR.replace("Sheet1!$B$2:$B$3", formula));
    let chart = projection(&xml);
    assert_eq!(
        chart.plot_area.groups[0].series[0]
            .values
            .formula
            .as_deref(),
        Some(formula),
        "the formula is an opaque string, re-emitted exactly"
    );
}

#[test]
fn the_embedded_workbook_is_a_typed_pointer_only() {
    let mut rels = BTreeMap::new();
    rels.insert(
        "rId3".to_owned(),
        EmbeddedRel {
            relationship_type:
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package"
                    .to_owned(),
            part_name: "word/embeddings/Microsoft_Excel_Worksheet1.xlsx".to_owned(),
        },
    );
    let xml = format!(
        r#"<?xml version="1.0"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:chart><c:plotArea>{CACHED_BAR}</c:plotArea></c:chart><c:externalData r:id="rId3"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"#
    );
    let read = read_chart_part(xml.as_bytes(), anchor(), &rels, ImportConfig::default());
    let chart = read.projection.expect("a projection");
    let part = chart.external_data.expect("the workbook pointer");
    assert_eq!(part.relationship_id, "rId3");
    assert_eq!(
        part.part_name,
        "word/embeddings/Microsoft_Excel_Worksheet1.xlsx"
    );
    assert!(!chart.plot_area.groups[0].series[0].values.points.is_empty());
}

#[test]
fn a_combo_chart_with_a_secondary_axis_projects_as_two_groups() {
    let inner = format!(
        r#"{CACHED_BAR}<c:lineChart><c:grouping val="standard"/><c:ser><c:idx val="1"/><c:order val="1"/><c:val><c:numRef><c:f>Sheet1!$C$2</c:f><c:numCache><c:ptCount val="1"/><c:pt idx="0"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser><c:marker val="1"/><c:axId val="1"/><c:axId val="3"/></c:lineChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/><c:majorGridlines/><c:crossAx val="1"/></c:valAx><c:valAx><c:axId val="3"/><c:axPos val="r"/><c:crossAx val="1"/></c:valAx>"#
    );
    let chart = projection(&chart_space(&inner));
    assert_eq!(
        chart.plot_area.groups.len(),
        2,
        "a combo chart is two groups"
    );
    assert!(matches!(
        chart.plot_area.groups[0].kind,
        ChartGroupKind::Bar { .. }
    ));
    assert!(matches!(
        chart.plot_area.groups[1].kind,
        ChartGroupKind::Line { marker: true, .. }
    ));
    assert_eq!(chart.plot_area.groups[1].axis_ids, vec![1, 3]);
    let axis_ids: Vec<u32> = chart.plot_area.axes.iter().map(|axis| axis.id).collect();
    assert_eq!(
        axis_ids,
        vec![1, 2, 3],
        "the secondary axis is a third entry"
    );
    assert_eq!(chart.plot_area.axes[0].kind, AxisKind::Category);
    assert_eq!(chart.plot_area.axes[1].kind, AxisKind::Value);
    assert!(chart.plot_area.axes[1].major_gridlines);
    assert_eq!(chart.plot_area.axes[2].position, Some(AxisPosition::Right));
}

#[test]
fn out_of_scope_chart_yields_no_projection_and_reports_it() {
    for family in [
        "bar3DChart",
        "line3DChart",
        "area3DChart",
        "pie3DChart",
        "surface3DChart",
        "surfaceChart",
        "stockChart",
        "radarChart",
        "bubbleChart",
        "ofPieChart",
    ] {
        let inner = format!(r#"<c:{family}><c:ser><c:idx val="0"/></c:ser></c:{family}>"#);
        let read = read(&chart_space(&inner));
        assert!(
            read.projection.is_none(),
            "{family} must not project: a family outside tier 1 declines whole"
        );
        assert_eq!(
            read.declined,
            Some(ChartDecline::OutOfScopeFamily(family.to_owned())),
            "{family} must decline by naming itself, so the report can say which"
        );
    }
}

#[test]
fn every_out_of_scope_construct_is_enumerated() {
    let in_series = [
        (r#"<c:dPt><c:idx val="0"/></c:dPt>"#, "dPt"),
        (r#"<c:explosion val="25"/>"#, "explosion"),
        (
            r#"<c:spPr><a:gradFill><a:gsLst/></a:gradFill></c:spPr>"#,
            "gradFill",
        ),
        (
            r#"<c:spPr><a:blipFill><a:blip/></a:blipFill></c:spPr>"#,
            "blipFill",
        ),
        (
            r#"<c:spPr><a:pattFill><a:fgClr/></a:pattFill></c:spPr>"#,
            "pattFill",
        ),
        (
            r#"<c:spPr><a:effectLst><a:outerShdw/></a:effectLst></c:spPr>"#,
            "effectLst",
        ),
    ];
    for (markup, expected) in in_series {
        let inner = CACHED_BAR.replace("</c:ser>", &format!("{markup}</c:ser>"));
        let read = read(&chart_space(&inner));
        assert!(
            read.unconsumed.contains(expected),
            "{expected} must be named as unconsumed; got {:?}",
            read.unconsumed
        );
        let placeable = expected != "explosion";
        assert_eq!(
            read.projection.as_ref().map(|chart| chart.coverage),
            Some(if placeable {
                ChartCoverage::Complete
            } else {
                ChartCoverage::Partial
            }),
            "{expected}"
        );
    }
    for (markup, expected) in [
        (
            r#"<c:dTable><c:showHorzBorder val="1"/></c:dTable>"#,
            "dTable",
        ),
        (r#"<c:spPr><a:solidFill/></c:spPr>"#, "spPr"),
    ] {
        let inner = format!("{CACHED_BAR}{markup}");
        let read = read(&chart_space(&inner));
        assert!(
            read.unconsumed.contains(expected),
            "{expected} must be named as unconsumed; got {:?}",
            read.unconsumed
        );
    }
    let xml = format!(
        r#"<?xml version="1.0"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:view3D><c:rotX val="15"/></c:view3D><c:plotArea>{CACHED_BAR}</c:plotArea></c:chart></c:chartSpace>"#
    );
    let read = read(xml.as_bytes());
    assert!(
        read.unconsumed.contains("view3D"),
        "c:view3D must be named; got {:?}",
        read.unconsumed
    );
}

#[test]
fn a_fully_modeled_chart_is_complete_coverage() {
    let read = read(&chart_space(CACHED_BAR));
    assert!(
        read.unconsumed.is_empty(),
        "nothing in this chart is outside the projection; got {:?}",
        read.unconsumed
    );
    let chart = read.projection.expect("a projection");
    assert_eq!(chart.coverage, ChartCoverage::Complete);
    assert!(
        chart.coverage.permits_regeneration(),
        "a complete projection is the only one a writer may regenerate from"
    );
}

#[test]
fn a_series_name_spelled_as_a_literal_c_v_is_read_and_does_not_cost_coverage() {
    const LITERAL_NAME: &str = r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>Series 1</c:v></c:tx><c:val><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>4.3</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart>"#;
    let read = read(&chart_space(LITERAL_NAME));
    assert!(
        read.unconsumed.is_empty(),
        "a literal series name is modeled, so nothing in this chart is a loss; got {:?}",
        read.unconsumed
    );
    let chart = read.projection.expect("a projection");
    assert_eq!(
        chart.coverage,
        ChartCoverage::Complete,
        "an unread `c:v` must not cost the chart its regeneration licence"
    );
    let name = chart.plot_area.groups[0].series[0]
        .name
        .as_ref()
        .expect("the literal series name must be read");
    assert_eq!(name.text, "Series 1");
    assert_eq!(
        name.formula, None,
        "a literal name has no formula to carry, and inventing one would be a \
         reference nothing resolves"
    );
}

#[test]
fn a_malformed_chart_part_does_not_fail_the_import() {
    for (name, xml, expected) in [
        (
            "a doctype",
            br#"<!DOCTYPE c:chartSpace><c:chartSpace/>"#.as_slice(),
            ChartDecline::Malformed,
        ),
        (
            "an unterminated tag",
            b"<c:chartSpace".as_slice(),
            ChartDecline::Malformed,
        ),
        (
            "a mismatched close tag",
            b"<c:chartSpace></wrong>".as_slice(),
            ChartDecline::Malformed,
        ),
        (
            "a part that is not a chart space at all",
            br#"<w:document xmlns:w="urn:w"/>"#.as_slice(),
            ChartDecline::Malformed,
        ),
        (
            "no elements at all",
            b"PK\x03\x04 this is a zip".as_slice(),
            ChartDecline::NothingToProject,
        ),
        ("nothing", b"".as_slice(), ChartDecline::NothingToProject),
        (
            "an unterminated chart space",
            b"<c:chartSpace><c:chart>".as_slice(),
            ChartDecline::NothingToProject,
        ),
        (
            "a well-formed but empty chart space",
            br#"<c:chartSpace xmlns:c="urn:c"/>"#.as_slice(),
            ChartDecline::NothingToProject,
        ),
        (
            "a chartex part",
            br#"<cx:chartSpace xmlns:cx="urn:chartex"><cx:chart/></cx:chartSpace>"#.as_slice(),
            ChartDecline::NothingToProject,
        ),
    ] {
        let read = read(xml);
        assert!(
            read.projection.is_none(),
            "{name}: a part that cannot be read must not yield a projection"
        );
        assert_eq!(
            read.declined,
            Some(expected),
            "{name}: the decline must be named, not merely present"
        );
    }
}

#[test]
fn a_chart_no_op_is_silent_and_its_populated_form_is_not() {
    let empty = read(&chart_space(CACHED_BAR));
    assert!(
        !empty.unconsumed.contains("layout"),
        "an empty c:layout is automatic layout, not a loss"
    );
    let manual = format!(
        r#"<c:layout><c:manualLayout><c:x val="0.1"/></c:manualLayout></c:layout>{CACHED_BAR}"#
    );
    let read = read(&chart_space(&manual));
    assert!(
        read.unconsumed.contains("layout"),
        "a manual c:layout IS a loss; got {:?}",
        read.unconsumed
    );
}

#[test]
fn a_chart_no_op_takes_its_subtree_with_it() {
    let inner = format!(
        r#"{CACHED_BAR}<c:extLst><c:ext uri="{{00000000-0000-0000-0000-000000000000}}" xmlns:c15="urn:c15"><c15:filteredSeriesTitle><c15:tx/></c15:filteredSeriesTitle></c:ext></c:extLst>"#
    );
    let read = read(&chart_space(&inner));
    assert!(
        read.unconsumed.is_empty(),
        "nothing inside a c:extLst is a loss; got {:?}",
        read.unconsumed
    );
    assert_eq!(
        read.projection.expect("a projection").coverage,
        ChartCoverage::Complete,
        "an extension list must not make a projection partial"
    );
}

#[test]
fn an_over_bound_chart_declines_rather_than_growing() {
    let points: String = (0..MAX_CHART_DATA_POINTS + 1)
        .map(|index| format!(r#"<c:pt idx="{index}"><c:v>1</c:v></c:pt>"#))
        .collect();
    let inner = format!(
        r#"<c:barChart><c:ser><c:idx val="0"/><c:val><c:numRef><c:numCache><c:ptCount val="1"/>{points}</c:numCache></c:numRef></c:val></c:ser></c:barChart>"#
    );
    let read = read(&chart_space(&inner));
    assert!(read.projection.is_none());
    assert_eq!(
        read.declined,
        Some(ChartDecline::OverBound("chart.dataRange.points"))
    );
}
