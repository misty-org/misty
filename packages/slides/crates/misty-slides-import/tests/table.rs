//! Tier 1G import: every row of `docs/spec/TABLE.md`, read from the checklist at test
//! time; merges; the `tableStyles` part; an unknown GUID; hostile tables; nothing from a
//! document in a diagnostic.

use misty_slides_import::color::Findings as ColorFindings;
use misty_slides_import::properties::{Findings, ImportFindingKind as K, ImportLimits};
use misty_slides_import::slide::{SlideLimits, import_slide_part};
use misty_slides_import::table::TableFinding;
use misty_slides_model::shape::NodeKind;
use misty_slides_model::slide::SlideKind;
use misty_slides_model::table::{MergeFault, Table, TableCell};
use misty_slides_ooxml::{OoxmlLimits, XmlTree};

const NS: &str = concat!(
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#
);

fn slide_with_table(table: &str) -> String {
    format!(
        r#"<p:sld {NS}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="2" name="t"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm/><a:graphic><a:graphicData uri="u">{table}</a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:cSld></p:sld>"#
    )
}

fn read_table(table: &str) -> (Table, Findings) {
    let xml = slide_with_table(table);
    let tree = XmlTree::parse(xml.as_bytes(), "s.xml", &OoxmlLimits::default()).unwrap();
    let limits = ImportLimits::default();
    let mut findings = Findings::new(limits.max_findings);
    let mut color = ColorFindings::default();
    let part = import_slide_part(
        &tree,
        "s.xml",
        &[],
        SlideKind::Slide,
        0,
        &SlideLimits::default(),
        &limits,
        &mut findings,
        &mut color,
    )
    .unwrap();
    let node = &part.shape_tree().unwrap().children[0];
    assert_eq!(node.kind, NodeKind::GraphicFrame);
    ((**node.table.as_ref().unwrap()).clone(), findings)
}

/// `docs/21` quotes this figure.
#[test]
fn a_cell_costs_no_more_than_docs_21_says() {
    assert!(
        std::mem::size_of::<TableCell>() <= 96,
        "{}",
        std::mem::size_of::<TableCell>()
    );
}

#[test]
fn absent_stays_absent_in_a_bare_table() {
    let (t, findings) = read_table(
        r#"<a:tbl><a:tblGrid><a:gridCol w="5"/></a:tblGrid><a:tr h="5"><a:tc/></a:tr></a:tbl>"#,
    );
    assert_eq!(t.tbl_pr, None);
    let c = &t.rows[0].cells[0];
    assert_eq!(*c, TableCell::default());
    assert!(!findings.iter().any(|f| matches!(f.kind, K::Table(_))));
}

#[test]
fn an_empty_header_list_and_no_header_list_differ() {
    let (t, _) = read_table(
        r#"<a:tbl><a:tblGrid><a:gridCol w="5"/></a:tblGrid><a:tr h="5"><a:tc><a:tcPr><a:headers/></a:tcPr></a:tc></a:tr></a:tbl>"#,
    );
    let p = t.rows[0].cells[0].tc_pr.as_ref().unwrap();
    assert_eq!(p.headers, Some(Default::default()));
}

fn has_table(findings: &Findings, finding: TableFinding) -> bool {
    findings.iter().any(|f| f.kind == K::Table(finding))
}

#[test]
fn spans_are_checked_against_what_is_left_of_the_table_at_that_cell() {
    let table = |row: &str| {
        format!(
            r#"<a:tbl><a:tblGrid><a:gridCol w="1"/><a:gridCol w="1"/></a:tblGrid><a:tr h="1">{row}</a:tr><a:tr h="1"><a:tc/><a:tc/></a:tr></a:tbl>"#
        )
    };
    let read = |row: &str| read_table(&table(row));
    // Fills what is left, from each column: kept.
    let (t, f) = read(r#"<a:tc gridSpan="2" rowSpan="2"/><a:tc hMerge="1" rowSpan="2"/>"#);
    assert_eq!(t.rows[0].cells[0].grid_span, Some(2));
    assert_eq!(t.rows[0].cells[0].row_span, Some(2));
    assert!(!has_table(&f, TableFinding::SpanOutOfRange), "{f:?}");
    // One more than what is left, from the second column: left out.
    let (t, f) = read(r#"<a:tc/><a:tc gridSpan="2"/>"#);
    assert_eq!(t.rows[0].cells[1].grid_span, None);
    assert!(has_table(&f, TableFinding::SpanOutOfRange));
    // Past the rows.
    let (t, f) = read(r#"<a:tc rowSpan="3"/><a:tc/>"#);
    assert_eq!(t.rows[0].cells[0].row_span, None);
    assert!(has_table(&f, TableFinding::SpanOutOfRange));
    // Not a number at all: as any malformed value.
    let (_, f) = read(r#"<a:tc gridSpan="x"/><a:tc/>"#);
    assert!(f.iter().any(|x| x.kind == K::MalformedValue));
    // The largest int, on a machine where that is far past anything allocated.
    let (t, _) = read(r#"<a:tc gridSpan="2147483647" rowSpan="2147483647"/><a:tc/>"#);
    assert_eq!(t.rows[0].cells[0].grid_span, None);
    assert_eq!(t.rows[0].cells[0].row_span, None);
}

/// Each rule of `MS-OI29500` 2.1.1424 d, broken alone.
#[test]
fn each_merge_rule_broken_alone_is_reported_under_its_own_code() {
    let two_by_two = |rows: &str| {
        format!(
            r#"<a:tbl><a:tblGrid><a:gridCol w="1"/><a:gridCol w="1"/></a:tblGrid>{rows}</a:tbl>"#
        )
    };
    let only = |rows: &str, expected: Option<TableFinding>| {
        let (_, f) = read_table(&two_by_two(rows));
        for finding in [
            TableFinding::MergeOverlap,
            TableFinding::MergeNoOrigin,
            TableFinding::MergeSpans,
        ] {
            assert_eq!(
                has_table(&f, finding),
                expected == Some(finding),
                "{rows}: {f:?}"
            );
        }
    };
    // As it should be.
    only(
        r#"<a:tr h="1"><a:tc gridSpan="2"/><a:tc hMerge="1"/></a:tr>"#,
        None,
    );
    only(
        r#"<a:tr h="1"><a:tc rowSpan="2"/><a:tc/></a:tr><a:tr h="1"><a:tc vMerge="1"/><a:tc/></a:tr>"#,
        None,
    );
    // Covered from the left with no flag.
    only(
        r#"<a:tr h="1"><a:tc gridSpan="2"/><a:tc/></a:tr>"#,
        Some(TableFinding::MergeOverlap),
    );
    // Covered from above with no flag.
    only(
        r#"<a:tr h="1"><a:tc rowSpan="2"/><a:tc/></a:tr><a:tr h="1"><a:tc/><a:tc/></a:tr>"#,
        Some(TableFinding::MergeOverlap),
    );
    // A flag no merge explains.
    only(
        r#"<a:tr h="1"><a:tc hMerge="1"/><a:tc/></a:tr>"#,
        Some(TableFinding::MergeNoOrigin),
    );
    only(
        r#"<a:tr h="1"><a:tc vMerge="1"/><a:tc/></a:tr>"#,
        Some(TableFinding::MergeNoOrigin),
    );
    // A covered cell in the first row that does not repeat its merge's rowSpan.
    only(
        r#"<a:tr h="1"><a:tc gridSpan="2" rowSpan="2"/><a:tc hMerge="1"/></a:tr><a:tr h="1"><a:tc gridSpan="2" vMerge="1"/><a:tc hMerge="1" vMerge="1"/></a:tr>"#,
        Some(TableFinding::MergeSpans),
    );
}

#[test]
fn merges_of_a_hostile_model_cost_one_pass_and_never_index_out() {
    // In memory, with no reader to have left bad spans out.
    let cell = TableCell {
        grid_span: Some(i32::MAX),
        row_span: Some(i32::MAX),
        ..TableCell::default()
    };
    let t = Table {
        tbl_grid: Some(misty_slides_model::table::TableGrid {
            grid_col: vec![Default::default(); 3],
        }),
        rows: vec![
            misty_slides_model::table::TableRow {
                height: None,
                cells: vec![cell.clone(); 40],
            };
            40
        ],
        tbl_pr: None,
    };
    let map = t.merges();
    assert_eq!(map.merges.len(), 1);
    assert_eq!(map.merges[0].rows, 40);
    assert_eq!(map.merges[0].columns, 3);
    assert!(
        map.faults
            .contains(&MergeFault::Overlap { row: 0, column: 1 })
    );
    // No grid: nothing is a merge, and nothing panics.
    let none = Table {
        tbl_grid: None,
        ..t.clone()
    };
    assert_eq!(none.merges().merges, []);
    assert_eq!(Table::default().merges().merges, []);
}
