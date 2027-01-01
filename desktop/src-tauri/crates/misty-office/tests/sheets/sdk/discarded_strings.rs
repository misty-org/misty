use std::io::{Cursor, Read, Write};

use misty_office::sheets::model::{CellRef, CellValue, Workbook};
use misty_office::sheets::sdk::{EditOperation, WorkbookSession};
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

fn parts(package: &[u8]) -> Vec<(String, String)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(package)).unwrap();
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let name = f.name().unwrap().into_owned();
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).unwrap();
        out.push((name, String::from_utf8_lossy(&buf).into_owned()));
    }
    out
}

fn part(package: &[u8], name: &str) -> Option<String> {
    parts(package)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, body)| body)
}

fn parts_containing(package: &[u8], needle: &str) -> Vec<String> {
    parts(package)
        .into_iter()
        .filter(|(_, body)| body.contains(needle))
        .map(|(name, _)| name)
        .collect()
}

const CONTENT_TYPES: &[u8] =
    b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>";
const ROOT_RELS: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
const WORKBOOK: &[u8] = br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
const WORKBOOK_RELS: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;

const SHARED: &[u8] = br#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2"><si><t>UnreferencedInTheOriginal</t></si><si><t>Used</t></si></sst>"#;
const SHEET: &[u8] = br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="s"><v>1</v></c></row></sheetData></worksheet>"#;

fn authored_xlsx() -> Vec<u8> {
    zip_parts(&[
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("xl/workbook.xml", WORKBOOK),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
        ("xl/sharedStrings.xml", SHARED),
        ("xl/worksheets/sheet1.xml", SHEET),
    ])
}

#[test]
fn text_from_an_undone_edit_does_not_reach_the_saved_file() {
    let mut session = WorkbookSession::with_sheet();
    let op = session.input_edit(0, CellRef::new(0, 0), "typo");
    session.edit(op).unwrap();
    session.undo().unwrap();

    let saved = session.save().unwrap();
    assert_eq!(
        parts_containing(&saved, "typo"),
        Vec::<String>::new(),
        "the undone text is still in the package: {:?}",
        part(&saved, "xl/sharedStrings.xml")
    );
    assert!(
        part(&saved, "xl/sharedStrings.xml").is_none(),
        "an empty shared-string part was written anyway"
    );
}

#[test]
fn a_formula_result_from_an_undone_edit_does_not_reach_the_saved_file() {
    let mut session = WorkbookSession::with_sheet();
    let op = session.input_edit(0, CellRef::new(0, 0), "=\"leaked-result\"");
    session.edit(op).unwrap();
    session.undo().unwrap();

    let saved = session.save().unwrap();
    assert_eq!(
        parts_containing(&saved, "leaked-result"),
        Vec::<String>::new(),
        "an undone formula's computed text is still in the package"
    );
}

#[test]
fn a_string_that_came_from_the_file_survives_an_edit_and_undo() {
    let mut session = WorkbookSession::open(authored_xlsx()).unwrap();
    let op = session.input_edit(0, CellRef::new(5, 5), "typo");
    session.edit(op).unwrap();
    session.undo().unwrap();

    let saved = session.save().unwrap();
    let sst = part(&saved, "xl/sharedStrings.xml").expect("the table is still written");
    assert!(
        sst.contains("UnreferencedInTheOriginal"),
        "an entry from the author's own file was dropped: {sst}"
    );
    assert!(
        !sst.contains("typo"),
        "the undone text is still there: {sst}"
    );

    let sheet = part(&saved, "xl/worksheets/sheet1.xml").unwrap();
    assert!(
        sheet.contains("<v>1</v>"),
        "the cell's shared-string index moved: {sheet}"
    );
    let reopened = WorkbookSession::open(saved).unwrap();
    assert_eq!(reopened.cell_input(0, CellRef::new(0, 0)), "Used");
}

#[test]
fn a_cell_still_reads_back_after_the_table_shrinks_beneath_it() {
    let mut session = WorkbookSession::open(authored_xlsx()).unwrap();
    let abandoned = session.workbook_mut().intern_string("alpha");
    let placed = session.workbook_mut().intern_string("beta");
    assert!(
        abandoned.index() < placed.index(),
        "the abandoned entry has to sit below the placed one for this to bite"
    );
    session
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(1, 0),
            value: CellValue::SharedString(placed),
        })
        .unwrap();

    let saved = session.save().unwrap();
    let sst = part(&saved, "xl/sharedStrings.xml").unwrap();
    assert!(
        !sst.contains("alpha"),
        "the abandoned string is still in: {sst}"
    );
    assert!(sst.contains("beta"), "the live string was dropped: {sst}");

    let reopened = WorkbookSession::open(saved).unwrap();
    assert_eq!(reopened.cell_input(0, CellRef::new(0, 0)), "Used");
    assert_eq!(reopened.cell_input(0, CellRef::new(1, 0)), "beta");
}

#[test]
fn a_discarded_string_stays_out_across_a_snapshot_round_trip() {
    let mut session = WorkbookSession::with_sheet();
    let op = session.input_edit(0, CellRef::new(0, 0), "typo");
    session.edit(op).unwrap();
    session.undo().unwrap();

    let snapshot = session.workbook().to_snapshot().expect("serialises");
    let restored = Workbook::from_snapshot(&snapshot).expect("loads");
    let saved = WorkbookSession::from_workbook(restored).save().unwrap();

    assert_eq!(
        parts_containing(&saved, "typo"),
        Vec::<String>::new(),
        "the snapshot laundered the undone text back into the file"
    );
}

#[test]
fn a_string_from_the_file_survives_a_snapshot_round_trip() {
    let session = WorkbookSession::open(authored_xlsx()).unwrap();
    let snapshot = session.workbook().to_snapshot().expect("serialises");
    let restored = Workbook::from_snapshot(&snapshot).expect("loads");

    let mut session = WorkbookSession::from_workbook(restored);
    let op = session.input_edit(0, CellRef::new(5, 5), "typo");
    session.edit(op).unwrap();
    session.undo().unwrap();

    let saved = session.save().unwrap();
    let sst = part(&saved, "xl/sharedStrings.xml").expect("the table is still written");
    assert!(
        sst.contains("UnreferencedInTheOriginal"),
        "the snapshot lost the author's unreferenced entry: {sst}"
    );
    assert!(
        !sst.contains("typo"),
        "the undone text is still there: {sst}"
    );
}

#[test]
fn writing_the_written_file_again_is_a_fixed_point() {
    let mut session = WorkbookSession::open(authored_xlsx()).unwrap();
    let op = session.input_edit(0, CellRef::new(0, 1), "kept");
    session.edit(op).unwrap();
    let once = session.save().unwrap();

    let twice = WorkbookSession::open(once.clone()).unwrap().save().unwrap();
    assert_eq!(
        part(&twice, "xl/sharedStrings.xml"),
        part(&once, "xl/sharedStrings.xml"),
        "the shared-string table changed on a second write"
    );
    assert_eq!(
        part(&twice, "xl/worksheets/sheet1.xml"),
        part(&once, "xl/worksheets/sheet1.xml"),
        "the sheet changed on a second write"
    );
}
