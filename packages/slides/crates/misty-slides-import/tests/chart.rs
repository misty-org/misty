//! Tier 1J import: charts read to the row, damage set aside with the deck open, workbooks
//! never read, and nothing dropped without a word.

use misty_slides_import::chart::{ChartLimits, chart_of, import_chart_part};
use misty_slides_import::color::Findings as ColorFindings;
use misty_slides_import::drawing::DrawingLimits;
use misty_slides_import::properties::{Findings, ImportLimits};
use misty_slides_model::chart::{ChartPart, c};
use misty_slides_model::properties::Float64;
use misty_slides_ooxml::{OoxmlLimits, XmlTree};

fn read_part(xml: &[u8], part: &str) -> Option<(ChartPart, Vec<String>)> {
    let tree = XmlTree::parse(xml, part, &OoxmlLimits::default()).ok()?;
    let import = ImportLimits::default();
    let mut findings = Findings::new(import.max_findings);
    let mut color = ColorFindings::default();
    let model = import_chart_part(
        &tree,
        part,
        &[],
        &ChartLimits::default(),
        DrawingLimits::default(),
        &import,
        &mut findings,
        &mut color,
    )
    .ok()?;
    let mut report: Vec<String> = findings
        .iter()
        .map(|f| format!("{} {} {:?}", f.kind.code(), f.element, f.attribute))
        .collect();
    report.extend(
        color
            .items
            .iter()
            .map(|f| format!("{} {}", f.kind.code(), f.element)),
    );
    Some((model, report))
}

fn bar(space: &c::ChartSpace) -> Option<&c::BarChart> {
    space.charts().iter().find_map(|chart| match chart {
        c::PlotAreaCharts::BarChart(bar) => Some(&**bar),
        _ => None,
    })
}

#[test]
fn an_axis_id_outside_32_bits_is_left_out_and_reported() {
    let xml = format!(
        r#"<c:chartSpace xmlns:c="{}"><c:chart><c:plotArea><c:barChart><c:axId val="4294967296"/><c:axId val="-2147483649"/><c:axId val="4294967295"/></c:barChart></c:plotArea></c:chart></c:chartSpace>"#,
        misty_slides_import::chart::NS_C[0]
    );
    let (model, report) = read_part(xml.as_bytes(), "ppt/charts/chart1.xml").unwrap();
    let family = bar(chart_of(&model).unwrap()).unwrap().clone();
    let got: Vec<Option<i64>> = family.ax_id.iter().map(|a| a.val).collect();
    assert_eq!(got, [None, None, Some(4_294_967_295)]);
    assert!(
        report.iter().any(|f| f.starts_with("SLIDES-IMF-0002 axId")),
        "{report:?}"
    );
}

#[test]
fn doubles_compare_by_value_and_a_nan_is_itself() {
    let xml = |val: &str| {
        format!(
            r#"<c:chartSpace xmlns:c="{}"><c:chart><c:plotArea><c:layout><c:manualLayout><c:x val="{val}"/></c:manualLayout></c:layout></c:plotArea></c:chart></c:chartSpace>"#,
            misty_slides_import::chart::NS_C[0]
        )
    };
    let read = |val: &str| read_part(xml(val).as_bytes(), "p").unwrap().0;
    assert_eq!(read("0.50"), read("0.5"));
    assert_eq!(read("NaN"), read("NaN"));
    assert_ne!(read("0.5"), read("0.6"));
    let model = read("-INF");
    let layout = chart_of(&model).unwrap().chart.as_ref().unwrap();
    let layout = layout.plot_area.as_ref().unwrap().layout.as_ref().unwrap();
    let x = layout.manual_layout.as_ref().unwrap().x.as_ref().unwrap();
    assert_eq!(x.val, Some(Float64::new(f64::NEG_INFINITY)));
}
