use misty_office::docs::import::ImportConfig;
use misty_office::docs::import::ImportMode;
use misty_office::docs::import::import_package;
use misty_office::docs::layout::compose::compose_page;
use misty_office::docs::layout::display::PaintItem;
use misty_office::docs::layout::document_layout::paginate_document;
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::ooxml::DocxPackage;
use misty_office::docs::ooxml::PackageLimits;
use std::io::Cursor;
use std::io::Write;
use zip::CompressionMethod;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DOCUMENT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:pPrDefault><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/>
<w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/></w:pPr>
</w:style>
<w:style w:type="paragraph" w:styleId="ListPara"><w:name w:val="List Paragraph"/>
<w:pPr><w:spacing w:before="0" w:after="160" w:line="240" w:lineRule="exact"/><w:contextualSpacing/></w:pPr>
</w:style>
<w:style w:type="paragraph" w:styleId="KeepPara"><w:name w:val="Keep"/>
<w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/><w:keepNext/></w:pPr>
</w:style>
<w:style w:type="paragraph" w:styleId="KeepLinesPara"><w:name w:val="Keep Lines"/>
<w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/><w:keepLines/><w:widowControl w:val="0"/></w:pPr>
</w:style>
<w:style w:type="paragraph" w:styleId="BreakPara"><w:name w:val="Break"/>
<w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/><w:pageBreakBefore/></w:pPr>
</w:style>
</w:styles>"#;

const THREE_LINE_SECTION: &str = r#"<w:sectPr><w:pgSz w:w="12240" w:h="720"/><w:pgMar w:top="0" w:right="0" w:bottom="0" w:left="0" w:header="0" w:footer="0" w:gutter="0"/></w:sectPr>"#;

const TALL_SECTION: &str = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="0" w:right="0" w:bottom="0" w:left="0" w:header="0" w:footer="0" w:gutter="0"/></w:sectPr>"#;

fn package(document: &str) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buffer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS),
        ("word/document.xml", document),
        ("word/styles.xml", STYLES),
    ] {
        zip.start_file(name, options).expect("a fresh zip entry");
        zip.write_all(body.as_bytes()).expect("writing a zip entry");
    }
    zip.finish().expect("finishing the zip");
    buffer.into_inner()
}

fn document_xml(body: &str, section: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}{section}</w:body></w:document>"#
    )
}

fn para(style: &str, extra: &str, text: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>{extra}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
    )
}

fn painted_baselines(document: &str) -> Vec<Vec<i32>> {
    let bytes = package(document);
    let mut docx = DocxPackage::open(&bytes, PackageLimits::default()).expect("a valid package");
    let imported = import_package(
        &mut docx,
        ImportConfig {
            mode: ImportMode::Semantic,
            ..ImportConfig::default()
        },
    )
    .expect("the fixture imports");
    let shaper = ParleyShaper::new();
    let pages = paginate_document(&imported.document, &shaper);
    pages
        .pages
        .iter()
        .map(|page| {
            compose_page(page)
                .items
                .iter()
                .filter_map(|item| match item {
                    PaintItem::Glyphs { run } if !run.is_marker => Some(run.origin.y.raw()),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

fn painted_per_page(document: &str) -> Vec<usize> {
    painted_baselines(document)
        .iter()
        .map(Vec::len)
        .collect::<Vec<_>>()
}

fn list_gap(extra: &str) -> i32 {
    let body = format!(
        "{}{}",
        para("ListPara", extra, "First item"),
        para("ListPara", extra, "Second item")
    );
    let pages = painted_baselines(&document_xml(&body, TALL_SECTION));
    let first = pages.first().expect("one page");
    assert_eq!(first.len(), 2, "both list items must paint");
    first[1] - first[0]
}

#[test]
fn adjacent_list_paragraphs_collapse_when_the_style_flag_stands() {
    let gap = list_gap("");
    assert_eq!(
        gap, 240,
        "w:contextualSpacing from the style must suppress the 160-twip \
         w:after between two adjacent ListParagraph paragraphs, leaving only \
         the exact 240-twip line; got {gap}"
    );
}

#[test]
fn cancelling_contextual_spacing_restores_the_gap_between_list_items() {
    let gap = list_gap(r#"<w:contextualSpacing w:val="0"/>"#);
    assert_eq!(
        gap, 400,
        "a paragraph that cancels w:contextualSpacing (ECMA-376 §17.17.4) must \
         get its w:after back: 240 twips of exact line plus 160 of spacing. A \
         gap of 240 here is the inherited flag surviving a cancellation the \
         cascade read as silence — the shape that cost the owner's NDA 8pt in \
         51 places; got {gap}"
    );
}

#[test]
fn a_style_page_break_before_still_breaks() {
    let body = format!(
        "{}{}",
        para("Normal", "", "Before"),
        para("BreakPara", "", "After")
    );
    assert_eq!(
        painted_per_page(&document_xml(&body, TALL_SECTION)),
        vec![1, 1],
        "a style that declares w:pageBreakBefore must still break the page"
    );
}

#[test]
fn cancelling_page_break_before_keeps_the_paragraph_on_the_same_page() {
    let body = format!(
        "{}{}",
        para("Normal", "", "Before"),
        para("BreakPara", r#"<w:pageBreakBefore w:val="0"/>"#, "After")
    );
    assert_eq!(
        painted_per_page(&document_xml(&body, TALL_SECTION)),
        vec![2],
        "w:pageBreakBefore w:val=\"0\" cancels the break the style contributes; \
         a second page here is a cancellation that never reached the paginator"
    );
}

fn four_lines(style: &str, extra: &str) -> Vec<usize> {
    let body = format!(
        "{}{}{}{}",
        para("Normal", "", "One"),
        para("Normal", "", "Two"),
        para(style, extra, "Three"),
        para("Normal", "", "Four")
    );
    painted_per_page(&document_xml(&body, THREE_LINE_SECTION))
}

#[test]
fn a_style_keep_next_pulls_the_paragraph_to_the_next_page() {
    assert_eq!(
        four_lines("KeepPara", ""),
        vec![2, 2],
        "the third paragraph must move to page 2 to stay with the fourth"
    );
}

#[test]
fn cancelling_keep_next_lets_the_paragraph_stay_on_its_page() {
    assert_eq!(
        four_lines("KeepPara", r#"<w:keepNext w:val="0"/>"#),
        vec![3, 1],
        "w:keepNext w:val=\"0\" cancels the style's keep-with-next; a 2/2 split \
         here is the inherited flag OR-ed back on"
    );
}

fn two_then_split(extra: &str) -> Vec<usize> {
    let split = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="KeepLinesPara"/>{extra}</w:pPr><w:r><w:t>Three</w:t><w:br/><w:t>Four</w:t></w:r></w:p>"#
    );
    let body = format!(
        "{}{}{split}",
        para("Normal", "", "One"),
        para("Normal", "", "Two"),
    );
    painted_per_page(&document_xml(&body, THREE_LINE_SECTION))
}

#[test]
fn a_style_keep_lines_moves_the_whole_paragraph() {
    assert_eq!(
        two_then_split(""),
        vec![2, 2],
        "a w:keepLines paragraph must not be split across the page boundary"
    );
}

#[test]
fn cancelling_keep_lines_lets_the_paragraph_split_again() {
    assert_eq!(
        two_then_split(r#"<w:keepLines w:val="0"/>"#),
        vec![3, 1],
        "w:keepLines w:val=\"0\" cancels the style's keep-lines-together; a 2/2 \
         split here is the inherited flag surviving the cancellation"
    );
}
