use std::io::{Cursor, Write};

use misty_office::sheets::import::{ModelOutcome, RetentionOutcome, import_package};
use misty_office::sheets::model::{CellRef, CellValue};
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

fn zip_parts(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in parts {
        writer.start_file(*name, opts).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

const ROOT_RELS: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
const WORKBOOK_RELS: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;

const LAST_ROW_1: u64 = 1_048_576;
const LAST_COL_1: u64 = 16_384;

const CONTENT_TYPES: &[u8] =
    b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>";

fn out_of_grid_in_package(bytes: &[u8]) -> Vec<String> {
    let mut found = Vec::new();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).unwrap();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        if !(name.ends_with(".xml") || name.ends_with(".rels")) {
            continue;
        }
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut entry, &mut xml).unwrap();

        for (attr, limit, axis) in [
            (" r=\"", LAST_ROW_1, "row"),
            (" min=\"", LAST_COL_1, "col"),
            (" max=\"", LAST_COL_1, "col"),
        ] {
            for value in attr_values(&xml, attr) {
                if let Ok(index) = value.parse::<u64>()
                    && !(1..=limit).contains(&index)
                {
                    found.push(format!("{name}: {axis} index {index}"));
                }
            }
        }

        for attr in [" r=\"", " ref=\"", " sqref=\"", " topLeftCell=\""] {
            for value in attr_values(&xml, attr) {
                for area in value.split_whitespace() {
                    for token in area.split(':') {
                        check_a1(&name, token, &mut found);
                    }
                }
            }
        }

        for element in ["f", "definedName"] {
            for text in element_texts(&xml, element) {
                for token in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '$')) {
                    check_a1(&name, token, &mut found);
                }
            }
        }
    }
    found
}

fn attr_values<'a>(xml: &'a str, attr: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find(attr) {
        rest = &rest[at + attr.len()..];
        let Some(end) = rest.find('"') else { break };
        out.push(&rest[..end]);
        rest = &rest[end + 1..];
    }
    out
}

fn element_texts<'a>(xml: &'a str, element: &str) -> Vec<&'a str> {
    let open = format!("<{element}");
    let close = format!("</{element}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find(&open) {
        rest = &rest[at + open.len()..];
        let Some(gt) = rest.find('>') else { break };
        if rest.as_bytes()[gt.saturating_sub(1)] == b'/' {
            rest = &rest[gt + 1..];
            continue;
        }
        rest = &rest[gt + 1..];
        let Some(end) = rest.find(&close) else { break };
        out.push(&rest[..end]);
        rest = &rest[end + close.len()..];
    }
    out
}

fn check_a1(part: &str, token: &str, found: &mut Vec<String>) {
    let token = token.rsplit('!').next().unwrap_or(token);
    let bare: String = token.chars().filter(|c| *c != '$').collect();
    let letters: String = bare.chars().take_while(char::is_ascii_alphabetic).collect();
    let digits = &bare[letters.len()..];
    if letters.is_empty() || digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return;
    }
    let mut col: u64 = 0;
    for c in letters.bytes() {
        col = col * 26 + u64::from(c.to_ascii_uppercase() - b'A' + 1);
        if col > u64::from(u32::MAX) {
            break;
        }
    }
    let row: u64 = digits.parse().unwrap_or(u64::MAX);
    if col > LAST_COL_1 || row > LAST_ROW_1 {
        found.push(format!("{part}: reference {token}"));
    }
}

fn beyond_the_grid_package() -> Vec<u8> {
    const WORKBOOK_DN: &[u8] = br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets><definedNames><definedName name="Fine">Data!$A$1</definedName><definedName name="Beyond">Data!$A$1:$ZZZZ$4294967295</definedName></definedNames></workbook>"#;

    let sheet_xml = br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
        <dimension ref="A1:ZZZZ4294967295"/>
        <cols>
          <col min="1" max="1" width="12" customWidth="1"/>
          <col min="20000" max="20005" width="30" customWidth="1"/>
          <col min="16380" max="16390" hidden="1"/>
        </cols>
        <sheetData>
          <row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>SUM(A1:A3)</f><v>1</v></c></row>
          <row r="2"><c r="A2"><f>SUM(A1:ZZZZ4294967295)</f><v>9</v></c></row>
          <row r="4294967295" ht="20" customHeight="1" hidden="1"><c r="ZZZZ4294967295"><v>7</v></c></row>
        </sheetData>
        <mergeCells count="2"><mergeCell ref="C1:D2"/><mergeCell ref="A1:ZZZZ4294967295"/></mergeCells>
      </worksheet>"#;

    zip_parts(&[
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("xl/workbook.xml", WORKBOOK_DN),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
        ("xl/worksheets/sheet1.xml", sheet_xml),
    ])
}

#[test]
fn references_past_the_grid_are_dropped_reported_and_never_written_back() {
    let import = import_package(beyond_the_grid_package()).unwrap();
    let sheet = &import.workbook.sheets[0];

    assert_eq!(
        sheet.cells.get(CellRef::new(0, 0)).map(|c| c.value.clone()),
        Some(CellValue::Number(1.0))
    );
    assert_eq!(
        sheet.merges,
        vec![misty_office::sheets::model::CellRange::new(
            CellRef::new(0, 2),
            CellRef::new(1, 3)
        )]
    );
    assert!(
        import
            .workbook
            .defined_names
            .iter()
            .any(|d| d.name == "Fine"),
        "an in-range name must not be collateral damage"
    );
    assert!(
        sheet.columns.sizes.contains_key(&0),
        "column A keeps its width"
    );

    assert_eq!(sheet.cells.len(), 3, "the out-of-grid cell is not stored");
    assert!(
        !import
            .workbook
            .defined_names
            .iter()
            .any(|d| d.name == "Beyond")
    );
    for (at, _) in sheet.cells.iter() {
        assert!(
            at.row < 1_048_576 && at.col < 16_384,
            "{at:?} escaped the grid"
        );
    }

    let features: Vec<(
        String,
        ModelOutcome,
        crate::export::grid_bounds::RetentionOutcome,
    )> = import
        .report
        .entries()
        .into_iter()
        .map(|e| (e.feature, e.model, e.retention))
        .collect();
    for expected in [
        "cellRef/outOfGrid",
        "mergeCell/outOfGrid",
        "definedName/outOfGrid",
        "col/outOfGrid",
        "row/outOfGrid",
        "f/outOfGrid",
        "dimension/outOfGrid",
    ] {
        assert!(
            features.iter().any(|(f, m, r)| f == expected
                && *m == ModelOutcome::Omitted
                && *r == RetentionOutcome::NotRetained),
            "report is missing {expected}: {features:?}"
        );
    }

    let written = misty_office::sheets::export::write_workbook(&import.workbook).unwrap();
    let escapes = out_of_grid_in_package(&written);
    assert!(
        escapes.is_empty(),
        "the written package addresses cells outside the grid: {escapes:#?}"
    );
}

#[test]
fn the_grid_walker_catches_what_it_is_pointed_at() {
    let escapes = out_of_grid_in_package(&beyond_the_grid_package());
    assert!(
        escapes.len() >= 4,
        "the walker must flag the source package's own escapes: {escapes:#?}"
    );
}
