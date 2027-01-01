use misty_office::docs::import::ImportConfig;
use misty_office::docs::import::ImportMode;
use misty_office::docs::import::import_package;
use misty_office::docs::layout::block::BlockFragment;
use misty_office::docs::layout::compose::compose_page;
use misty_office::docs::layout::display::PaintItem;
use misty_office::docs::layout::document_layout::paginate_document;
use misty_office::docs::layout::flow::build_galley_with_report;
use misty_office::docs::layout::fonts::family_name;
use misty_office::docs::layout::page::Page;
use misty_office::docs::layout::resolve::Disposition;
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::layout::units::Twip;
use misty_office::docs::model::v1::Document;
use misty_office::docs::ooxml::DocxPackage;
use misty_office::docs::ooxml::PackageLimits;
use std::collections::BTreeSet;
use std::io::Cursor;
use std::io::Write;
use zip::CompressionMethod;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const MISSING_SERIF: &str = "Chancery Antiqua Deed";

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
<Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/>
</Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DOCUMENT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/>
</Relationships>"#;

fn styles_xml() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/>
<w:rPr><w:rFonts w:ascii="{MISSING_SERIF}" w:hAnsi="{MISSING_SERIF}"/><w:sz w:val="24"/></w:rPr></w:style>
</w:styles>"#
    )
}

fn font_table_xml(declare_roman: bool) -> String {
    let family = if declare_roman {
        r#"<w:family w:val="roman"/>"#
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:font w:name="{MISSING_SERIF}"><w:charset w:val="00"/>{family}<w:pitch w:val="variable"/></w:font>
<w:font w:name="Calibri"><w:charset w:val="00"/><w:family w:val="swiss"/><w:pitch w:val="variable"/></w:font>
</w:fonts>"#
    )
}

const PARAGRAPH: &str = "The Recipient acknowledges that the Confidential Information \
disclosed under this Agreement is and shall remain the exclusive property of the Disclosing \
Party, and that no licence, assignment or other right in respect of it is granted or implied \
by this Agreement or";

fn document_xml(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
{body}
<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr>
</w:body></w:document>"#
    )
}

fn one_paragraph() -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{PARAGRAPH}</w:t></w:r></w:p>"#)
}

fn package_with(declare_roman: bool, body: &str) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buffer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES.to_owned()),
        ("_rels/.rels", ROOT_RELS.to_owned()),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS.to_owned()),
        ("word/document.xml", document_xml(body)),
        ("word/styles.xml", styles_xml()),
        ("word/fontTable.xml", font_table_xml(declare_roman)),
    ] {
        zip.start_file(name, options).expect("a fresh zip entry");
        zip.write_all(body.as_bytes()).expect("writing a zip entry");
    }
    zip.finish().expect("finishing the zip");
    buffer.into_inner()
}

fn imported(declare_roman: bool) -> Document {
    imported_body(declare_roman, &one_paragraph())
}

fn imported_body(declare_roman: bool, body: &str) -> Document {
    let bytes = package_with(declare_roman, body);
    let mut docx = DocxPackage::open(&bytes, PackageLimits::default()).expect("a valid package");
    import_package(
        &mut docx,
        ImportConfig {
            mode: ImportMode::Semantic,
            ..ImportConfig::default()
        },
    )
    .expect("the fixture imports")
    .document
}

fn pages(declare_roman: bool) -> Vec<Page> {
    paginate_document(&imported(declare_roman), &ParleyShaper::new()).pages
}

fn painted_families(page: &Page) -> BTreeSet<&'static str> {
    compose_page(page)
        .items
        .iter()
        .filter_map(|item| match item {
            PaintItem::Glyphs { run } => Some(
                family_name(run.font)
                    .expect("no host face can supply an invented family, so this is bundled"),
            ),
            _ => None,
        })
        .collect()
}

fn body_lines(page: &Page) -> usize {
    page.placed
        .iter()
        .filter_map(|placed| match &placed.fragment {
            BlockFragment::Paragraph { lines, .. } => Some(lines.lines.len()),
            BlockFragment::TableRow { .. } => None,
        })
        .sum()
}

#[test]
fn the_declared_serif_is_painted_with_liberation_serif() {
    let pages = pages(true);
    let page = pages.first().expect("one page");
    let families = painted_families(page);
    assert_eq!(
        families,
        BTreeSet::from(["Liberation Serif"]),
        "the font table declares <w:family w:val=\"roman\"/> for {MISSING_SERIF}, so it must be \
         painted with the bundled serif (Times New Roman's metric partner, which is what \
         LibreOffice substitutes) — painting it with a sans face means the declared class never \
         reached FontResolver"
    );
}

#[test]
fn a_declared_serif_wraps_one_line_tighter_than_the_sans_default() {
    let declared = pages(true);
    assert_eq!(declared.len(), 1, "the fixture is one page");
    assert_eq!(
        body_lines(&declared[0]),
        3,
        "shaped with the declared serif this paragraph is three lines; four means the shaper \
         classified the face by its name and set it in a wider sans"
    );
}

#[test]
fn an_undeclared_face_still_falls_to_the_name_heuristic() {
    let undeclared = pages(false);
    let page = undeclared.first().expect("one page");
    assert_eq!(
        painted_families(page),
        BTreeSet::from(["Liberation Sans"]),
        "with nothing declared there is no signal but the name, which contains no generic \
         substring, so the sans default stands"
    );
    assert_eq!(
        body_lines(page),
        4,
        "the wider sans setting is what wrapped the customer document's paragraph to four lines"
    );
}

fn reported_family(declare_roman: bool) -> (&'static str, Disposition) {
    let document = imported(declare_roman);
    let (_galley, report) = build_galley_with_report(&document, &ParleyShaper::new(), Twip(9_026));
    let record = report
        .substitutions()
        .find(|record| record.requested == MISSING_SERIF)
        .expect("a face we do not have must be reported, never silently swapped");
    (record.resolved_family, record.disposition)
}

#[test]
fn a_substitution_driven_by_the_declaration_is_still_reported() {
    assert_eq!(
        reported_family(true),
        ("Liberation Serif", Disposition::Fallback),
        "a generic-class match is not metric-compatible and must not claim to be,          and it must not go silent just because it is now a better guess"
    );
    assert_eq!(
        reported_family(false),
        ("Liberation Sans", Disposition::Fallback)
    );
}

#[test]
fn the_shaped_family_and_the_resolved_face_agree() {
    for declare_roman in [true, false] {
        let pages = pages(declare_roman);
        let page = pages.first().expect("one page");
        let painted = painted_families(page);
        let (resolved, _) = reported_family(declare_roman);
        assert_eq!(
            painted,
            BTreeSet::from([resolved]),
            "the shaper painted {painted:?} while the resolver resolved to              {resolved:?} (declared roman: {declare_roman}) — the shaped and the              outlined face have diverged, which is the failure the declared class              has to reach BOTH seams to prevent"
        );
    }
}

#[test]
fn doubling_a_run_length_does_not_double_the_substitution_lookups() {
    fn occurrences(repeats: usize) -> u32 {
        let text = PARAGRAPH.repeat(repeats);
        let body = format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#);
        let document = imported_body(true, &body);
        let (_galley, report) =
            build_galley_with_report(&document, &ParleyShaper::new(), Twip(9_026));
        report
            .substitutions()
            .find(|record| record.requested == MISSING_SERIF)
            .expect("the substitution is reported")
            .occurrences
    }

    let single = occurrences(1);
    let doubled = occurrences(2);
    assert_eq!(single, 1, "one run resolves its family exactly once");
    assert_eq!(
        doubled, single,
        "doubling the run's text must not change how many times its family is \
         resolved ({single} -> {doubled}); a count that tracks the text length \
         means the lookup moved onto the per-character or per-glyph path"
    );
}
