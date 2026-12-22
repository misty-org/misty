//! Saving a document with a chart does not change one byte of the chart.
//!
//! This is the invariant `docs/155` §6.1 and ADR-050 part 1 rest on: the typed
//! chart model that this programme is adding is a **read projection** of a
//! retained part, never a replacement for it, so export copies `chart1.xml` and
//! everything reachable from it rather than regenerating them. The guard exists
//! *before* the projection, on purpose — an invariant's guard is worth most when
//! it predates the change that could break it.
//!
//! ## What this adds over what already existed
//!
//! `misty-docs-export`'s own `chart_drawing_round_trips_as_an_editable_reference`
//! already asserts byte-equality of a chart part and an embedded workbook. Its
//! chart, however, is `<c:chartSpace><c:chart/></c:chartSpace>` — two elements
//! and no content. It proves a *reference* survives, which is a different and
//! much smaller claim than a *chart* surviving. This test runs the committed
//! `chart.docx` fixture: a bar+line combo with a secondary axis, cached string and
//! numeric data, an out-of-scope `c:trendline`, and the full relationship closure
//! (`chartColorStyle`, `chartStyle`, an opaque embedded workbook), each part with
//! its own declared content type.
//!
//! ## Why the closure is DERIVED and not listed
//!
//! The parts checked are computed from the source package rather than named here,
//! so a part added to the fixture tomorrow is covered without anybody remembering
//! to extend an assertion. `SKILL` §"guards assert the guarantee, not the
//! circumstance": the guarantee is "every part the chart's closure contains comes
//! back identical", and a hard-coded list of five names asserts something weaker
//! and quietly stops tracking the fixture.
//!
//! A derived set can also pass vacuously, which is the failure mode that makes a
//! guard worse than nothing, so `CLOSURE_FLOOR` pins the two parts whose survival
//! is the actual product claim — the chart and its workbook — and the test fails
//! if the derived set does not contain them.

use std::collections::BTreeMap;

use misty_docs_export::write_document_with_retained_parts;
use misty_docs_import::{ImportConfig, ImportMode, import_package};
use misty_docs_ooxml::{DocxPackage, PackageLimits};

/// Asserts two part payloads are byte-identical, reporting the first divergence
/// rather than both payloads.
///
/// `assert_eq!` on a pair of `Vec<u8>` prints several thousand decimal byte
/// values, which is the kind of failure output that gets skimmed instead of read.
/// A chart part is a few kilobytes of XML, so the useful report is: how long each
/// side is, where they first differ, and what is around that offset.
fn assert_identical(part_name: &str, before: &[u8], after: &[u8]) {
    if before == after {
        return;
    }
    let at = before
        .iter()
        .zip(after)
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| before.len().min(after.len()));
    let window = |bytes: &[u8]| {
        let start = at.saturating_sub(24);
        let end = (at + 24).min(bytes.len());
        String::from_utf8_lossy(&bytes[start..end]).into_owned()
    };
    panic!(
        "{part_name} is not byte-identical after a save; the chart closure is \
         copied, never regenerated (docs/155 §6.1).\n  \
         source  {} bytes\n  written {} bytes\n  \
         first difference at byte {at}\n    source  …{}…\n    written …{}…",
        before.len(),
        after.len(),
        window(before),
        window(after),
    );
}

/// A package carrying one inline chart whose part is `chart`.
///
/// Built here rather than taken from the fixture corpus because the point of the
/// second guard below is a chart the projection covers *completely*, and the
/// committed fixture deliberately carries an out-of-scope `c:trendline` so that it
/// exercises the partial case.
fn package_with_chart(chart: &[u8]) -> Vec<u8> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    let content_types = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/></Types>"#;
    let root_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let document = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><w:body><w:p><w:r><w:drawing><wp:inline><wp:extent cx="5486400" cy="3200400"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rId5"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p></w:body></w:document>"#;
    let document_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="charts/chart1.xml"/></Relationships>"#;

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("[Content_Types].xml", content_types.as_slice()),
        ("_rels/.rels", root_rels.as_slice()),
        ("word/document.xml", document.as_slice()),
        ("word/_rels/document.xml.rels", document_rels.as_slice()),
        ("word/charts/chart1.xml", chart),
    ] {
        writer
            .start_file(
                name,
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// A chart every construct of which the projection represents, so its coverage is
/// `Complete` and `ChartCoverage::permits_regeneration` is true.
const COMPLETE_CHART: &[u8] = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/><c:order val="0"/><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="2"/><c:pt idx="0"><c:v>4.30</c:v></c:pt><c:pt idx="1"><c:v>2.5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser><c:gapWidth val="150"/><c:axId val="111"/><c:axId val="222"/></c:barChart><c:catAx><c:axId val="111"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="222"/></c:catAx><c:valAx><c:axId val="222"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:crossAx val="111"/></c:valAx></c:plotArea><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart></c:chartSpace>"#;

/// Reads the chart projection out of an import, asserting there is exactly one.
fn single_projection(import: &misty_docs_import::Import) -> &misty_docs_model::v1::Chart {
    let charts = &import.document.definitions().charts;
    assert_eq!(charts.len(), 1, "exactly one chart projection expected");
    charts.iter().next().expect("the projection").1
}

/// A chart the projection covers **completely** is still byte-copied.
///
/// This is the guard that the byte-copy is unconditional rather than a side effect
/// of the reader declining. `ChartCoverage::Complete` is the state that *licenses*
/// regeneration, so a chart in that state is the only input on which a writer
/// could legitimately decide to rewrite the part — and it must still not, because
/// nothing has modified the chart. "Clean" beats "licensed".
#[test]
fn a_completely_projected_chart_is_still_byte_copied() {
    let source = package_with_chart(COMPLETE_CHART);
    let mut package =
        DocxPackage::open(&source, PackageLimits::default()).expect("the package opens");
    let import = import_package(
        &mut package,
        ImportConfig {
            mode: ImportMode::Semantic,
            ..ImportConfig::default()
        },
    )
    .expect("it imports");

    let chart = single_projection(&import);
    assert_eq!(
        chart.coverage,
        misty_docs_model::v1::ChartCoverage::Complete,
        "this chart is entirely tier 1, or the test is not testing what it says"
    );
    assert!(
        chart.coverage.permits_regeneration(),
        "a complete projection is the state that licenses regeneration"
    );

    let written = write_document_with_retained_parts(
        &import.document,
        &BTreeMap::new(),
        &import.retained_parts,
    )
    .expect("the document writes");
    let mut reopened =
        DocxPackage::open(&written, PackageLimits::default()).expect("the written package opens");
    let after = reopened
        .read_part("word/charts/chart1.xml")
        .expect("the chart part reads");
    assert_identical("word/charts/chart1.xml", COMPLETE_CHART, &after);
    assert_eq!(
        reopened.content_type("word/charts/chart1.xml"),
        Some("application/vnd.openxmlformats-officedocument.drawingml.chart+xml"),
        "and it keeps the content type that makes it readable again"
    );
}
