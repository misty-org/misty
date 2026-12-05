use std::io::Write;

use super::*;

fn package(dir: &Path, name: &str, entries: &[(&str, &str)]) -> PathBuf {
    let path = dir.join(name);
    let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for (entry, text) in entries {
        writer
            .start_file(*entry, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(text.as_bytes()).unwrap();
    }
    writer.finish().unwrap();
    path
}

fn prepared(path: &Path) -> PreparedAgentDocument {
    prepare_document_sync(path.to_str().unwrap()).unwrap()
}

fn failed(path: &Path) -> String {
    prepare_document_sync(path.to_str().unwrap())
        .unwrap_err()
        .to_string()
}

fn paragraph(text: &str) -> String {
    format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
}

fn heading(text: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

#[test]
fn a_word_document_is_cut_at_its_headings_with_entities_read() {
    let dir = tempfile::tempdir().unwrap();
    let body = [
        paragraph("Before   any heading"),
        heading("Budget &amp; plan"),
        paragraph("Costs &lt;5k&gt;"),
        paragraph(""),
        paragraph("Ship by &quot;Friday&quot; &apos;26"),
        heading("Empty heading"),
        heading("Risks"),
        paragraph("None yet"),
    ]
    .concat();
    let xml = format!("<w:document><w:body>{body}</w:body></w:document>");
    let path = package(dir.path(), "plan.docx", &[("word/document.xml", &xml)]);
    let document = prepared(&path);
    assert_eq!(
        document.mime_type,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    );
    let sections: Vec<(&str, &str, &str)> = document
        .sections
        .iter()
        .map(|section| {
            (
                section.kind.as_str(),
                section.locator.as_str(),
                section.text.as_str(),
            )
        })
        .collect();
    assert_eq!(
        sections,
        [
            ("section", "Document", "Before any heading"),
            (
                "section",
                "Budget & plan",
                "Costs <5k>\nShip by \"Friday\" '26"
            ),
            ("section", "Risks", "None yet"),
        ]
    );
    assert!(!document.truncated);
}

#[test]
fn a_word_document_with_no_text_is_one_empty_section() {
    let dir = tempfile::tempdir().unwrap();
    let path = package(
        dir.path(),
        "blank.docx",
        &[("word/document.xml", "<w:document/>")],
    );
    let document = prepared(&path);
    assert_eq!(document.sections.len(), 1);
    assert_eq!(document.sections[0].locator, "Document");
    assert_eq!(document.sections[0].text, "");
}

#[test]
fn a_word_document_that_isnt_one_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let hollow = package(dir.path(), "hollow.docx", &[("word/other.xml", "<x/>")]);
    assert!(failed(&hollow).starts_with("Could not read DOCX content"));
    let text = dir.path().join("fake.docx");
    fs::write(&text, "just text").unwrap();
    assert!(failed(&text).starts_with("Could not read document package"));
}

#[test]
fn slides_come_in_their_own_order_not_the_packages() {
    let dir = tempfile::tempdir().unwrap();
    let path = package(
        dir.path(),
        "deck.pptx",
        &[
            ("ppt/slides/slide10.xml", "<p:sld><a:t>Tenth</a:t></p:sld>"),
            ("ppt/slides/slide2.xml", "<p:sld><a:t>Second</a:t></p:sld>"),
            ("ppt/slides/_rels/slide2.xml.rels", "<Relationships/>"),
            (
                "ppt/slides/slide1.xml",
                "<p:sld><a:t>First  slide</a:t></p:sld>",
            ),
            ("ppt/presentation.xml", "<p:presentation/>"),
        ],
    );
    let document = prepared(&path);
    let slides: Vec<(&str, &str)> = document
        .sections
        .iter()
        .map(|section| (section.locator.as_str(), section.text.as_str()))
        .collect();
    assert_eq!(
        slides,
        [("1", "First slide"), ("2", "Second"), ("3", "Tenth")]
    );
    assert!(document
        .sections
        .iter()
        .all(|section| section.kind == "slide"));
}

#[test]
fn a_deck_with_no_slides_is_read_as_plain_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = package(
        dir.path(),
        "empty.pptx",
        &[("ppt/presentation.xml", "<p/>")],
    );
    let document = prepared(&path);
    assert_eq!(document.sections[0].kind, "lines");
}

fn workbook(dir: &Path, sheets: &[(&str, &str)]) -> PathBuf {
    let listed: String = sheets
        .iter()
        .enumerate()
        .map(|(index, (name, _))| {
            format!(
                r#"<sheet name="{name}" sheetId="{}" r:id="rId{}"/>"#,
                index + 1,
                index + 1
            )
        })
        .collect();
    let related: String = (1..=sheets.len())
        .map(|index| {
            format!(
                r#"<Relationship Id="rId{index}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{index}.xml"/>"#
            )
        })
        .collect();
    let content_types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>"#;
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let book = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{listed}</sheets></workbook>"#
    );
    let book_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{related}</Relationships>"#
    );
    let sheet_files: Vec<(String, String)> = sheets
        .iter()
        .enumerate()
        .map(|(index, (_, rows))| {
            (
                format!("xl/worksheets/sheet{}.xml", index + 1),
                format!(
                    r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>"#
                ),
            )
        })
        .collect();
    let mut entries: Vec<(&str, &str)> = vec![
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", root_rels),
        ("xl/workbook.xml", &book),
        ("xl/_rels/workbook.xml.rels", &book_rels),
    ];
    for (name, text) in &sheet_files {
        entries.push((name, text));
    }
    package(dir, "book.xlsx", &entries)
}

#[test]
fn each_sheet_of_a_workbook_is_a_section_named_by_its_range() {
    let dir = tempfile::tempdir().unwrap();
    let rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>name</t></is></c><c r="B1" t="inlineStr"><is><t>total</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>Alpha</t></is></c><c r="B2"><v>10</v></c></row>"#;
    let path = workbook(dir.path(), &[("Data", rows), ("Empty", "")]);
    let document = prepared(&path);
    assert_eq!(document.sections.len(), 2);
    assert_eq!(document.sections[0].kind, "sheet");
    assert_eq!(document.sections[0].locator, "Data!A1:B2");
    assert_eq!(document.sections[0].text, "name\ttotal\nAlpha\t10");
    assert_eq!(document.sections[1].locator, "Empty!A1");
    assert_eq!(document.sections[1].text, "");
}

#[test]
fn a_workbook_that_wont_open_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.xlsx");
    fs::write(&path, "not a workbook").unwrap();
    assert!(failed(&path).starts_with("Could not open spreadsheet"));
}

#[test]
fn a_long_csv_is_cut_into_ranges_of_five_hundred_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.csv");
    let mut text = String::from("a,b,c\n");
    for row in 0..700 {
        text.push_str(&format!("{row},x\n"));
    }
    fs::write(&path, text).unwrap();
    let document = prepared(&path);
    let locators: Vec<&str> = document
        .sections
        .iter()
        .map(|section| section.locator.as_str())
        .collect();
    assert_eq!(locators, ["Sheet1!A1:C500", "Sheet1!A501:B701"]);
    assert_eq!(document.mime_type, "text/csv");
}

#[test]
fn columns_are_named_as_spreadsheets_name_them() {
    use super::tables::spreadsheet_column_name as name;
    let names: Vec<String> = [0, 1, 26, 27, 52, 702, 703].map(name).to_vec();
    assert_eq!(names, ["A", "A", "Z", "AA", "AZ", "ZZ", "AAA"]);
}

#[test]
fn text_past_the_limit_is_cut_on_a_character_boundary() {
    let mut sections = vec![
        PreparedDocumentSection {
            kind: "lines".into(),
            locator: "1-1".into(),
            text: "a".repeat(MAX_AGENT_DOCUMENT_TEXT_BYTES - 1),
        },
        PreparedDocumentSection {
            kind: "lines".into(),
            locator: "2-2".into(),
            text: "é and more".into(),
        },
        PreparedDocumentSection {
            kind: "lines".into(),
            locator: "3-3".into(),
            text: "gone".into(),
        },
    ];
    assert!(cap_document_text(&mut sections));
    assert_eq!(sections[1].text, "");
    assert_eq!(sections[2].text, "");
    let mut short = vec![PreparedDocumentSection {
        kind: "lines".into(),
        locator: "1-1".into(),
        text: "fine".into(),
    }];
    assert!(!cap_document_text(&mut short));
    assert_eq!(truncate_utf8("héllo", 2), "h");
    assert_eq!(truncate_utf8("héllo", 3), "hé");
    assert_eq!(truncate_utf8("hi", 10), "hi");
}

#[test]
fn a_document_gets_its_kind_from_its_extension() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("README");
    fs::write(&path, "").unwrap();
    let document = prepared(&path);
    assert_eq!(document.mime_type, "application/octet-stream");
    assert_eq!(document.sections.len(), 1);
    assert_eq!(
        (
            document.sections[0].kind.as_str(),
            document.sections[0].locator.as_str()
        ),
        ("section", "1")
    );
    assert!(document.document_id.starts_with("document_"));
    for (extension, mime) in [
        ("md", "text/markdown"),
        ("TXT", "text/plain"),
        ("jpeg", "image/jpeg"),
        ("webp", "image/webp"),
    ] {
        assert_eq!(document_mime(&extension.to_ascii_lowercase()), mime);
    }
    assert!(failed(dir.path()).starts_with("Could not read document"));
    assert!(failed(&dir.path().join("absent.txt")).starts_with("Could not read document"));
}

#[test]
fn a_pdf_with_no_text_or_no_pdf_inside_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>",
        "<< /Length 0 >>\nstream\n\nendstream",
    ];
    let mut pdf = "%PDF-1.4\n".to_owned();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let xref = pdf.len();
    pdf.push_str("xref\n0 5\n0000000000 65535 f \n");
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    ));
    let blank = dir.path().join("scan.pdf");
    fs::write(&blank, pdf).unwrap();
    assert_eq!(
        failed(&blank),
        "unsupported_content: PDF contains no embedded text"
    );
    let junk = dir.path().join("junk.pdf");
    fs::write(&junk, "not a pdf").unwrap();
    assert!(failed(&junk).contains("PDF"));
}

#[test]
fn xml_is_read_as_its_words_and_entry_numbers_as_digits() {
    assert_eq!(strip_xml("<a>x</a><b>y &amp; z</b>"), " x  y & z ");
    assert_eq!(natural_entry_number("ppt/slides/slide12.xml"), 12);
    assert_eq!(natural_entry_number("content.xml"), u64::MAX);
}
