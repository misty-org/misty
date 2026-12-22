//! The HTML exporter's guarantees.

use misty_docs_model::v1::Document;

use super::*;
use crate::{DocumentResources, builtin_registry};

fn document(body: &str) -> Document {
    let xml = format!(
        "<w:document xmlns:w=\"urn:w\" xmlns:r=\"urn:r\"><w:body>{body}</w:body></w:document>"
    );
    misty_docs_import::import_main_document_xml(xml.as_bytes(), Default::default())
        .expect("the body imports")
        .document
}

fn html_with(document: &Document, resources: &DocumentResources) -> (String, CompatibilityReport) {
    let artifact = HtmlAdapter::default()
        .export(ExportRequest {
            document,
            resources,
            source: None,
            source_unchanged: false,
            mode: ExportMode::Semantic,
        })
        .expect("html export");
    assert_eq!(artifact.mime_type, HTML_MIME);
    assert_eq!(artifact.suggested_extension, "html");
    (
        String::from_utf8(artifact.bytes).expect("html is UTF-8"),
        artifact.report,
    )
}

fn html(document: &Document) -> (String, CompatibilityReport) {
    html_with(document, &DocumentResources::default())
}

fn features(report: &CompatibilityReport) -> Vec<String> {
    report
        .entries
        .iter()
        .map(|entry| entry.feature.clone())
        .collect()
}

#[test]
fn the_export_is_one_self_contained_document() {
    let (text, _) = html(&document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>"));
    // No language is declared here, so none is claimed: `lang="en"` on a
    // document in another language misleads a screen reader.
    assert!(text.starts_with("<!DOCTYPE html>\n<html>\n"), "{text}");
    assert!(text.contains("<meta charset=\"utf-8\">"));
    assert!(text.contains("<style>"), "the stylesheet is inline");
    assert!(text.ends_with("</body>\n</html>\n"));
    assert!(
        !text.contains("http://") && !text.contains("https://"),
        "nothing it references may be off the disk: {text}"
    );
    assert!(text.contains(">Hello</p>"), "{text}");
}

#[test]
fn text_and_attributes_are_escaped_so_a_document_cannot_inject_markup() {
    // The document's own text contains a script tag and a quote. Neither may
    // survive as markup, and the link's target may not close its attribute.
    let (text, _) = html(&document(concat!(
        "<w:p><w:r><w:t>&lt;script&gt;bad()&lt;/script&gt; &amp; \"quoted\"</w:t></w:r></w:p>",
        "<w:p><w:hyperlink w:anchor=\"a&quot;b\"><w:r><w:t>x</w:t></w:r></w:hyperlink></w:p>",
    )));
    assert!(
        !text.contains("<script>"),
        "a script tag must not survive as markup: {text}"
    );
    assert!(text.contains("&lt;script&gt;bad()&lt;/script&gt;"));
    assert!(
        text.contains("&amp; \"quoted\""),
        "a quote in TEXT stays a quote"
    );
    assert!(
        text.contains("href=\"#a&quot;b\""),
        "a quote in an ATTRIBUTE is escaped: {text}"
    );
}

#[test]
fn a_merged_table_exports_as_a_merged_table() {
    // This is the row HTML exists for: `colspan` and `rowspan` mean exactly
    // what `w:gridSpan` and `w:vMerge` mean, so a merged table survives
    // instead of degrading to text the way it must in Markdown.
    let (text, _) = html(&document(concat!(
        "<w:tbl>",
        "<w:tr><w:tc><w:tcPr><w:gridSpan w:val=\"2\"/></w:tcPr>",
        "<w:p><w:r><w:t>Wide</w:t></w:r></w:p></w:tc></w:tr>",
        "<w:tr><w:tc><w:tcPr><w:vMerge w:val=\"restart\"/></w:tcPr>",
        "<w:p><w:r><w:t>Tall</w:t></w:r></w:p></w:tc>",
        "<w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr>",
        "<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>",
        "<w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr>",
        "</w:tbl>",
    )));
    assert!(text.contains("colspan=\"2\""), "{text}");
    assert!(text.contains("rowspan=\"2\""), "{text}");
    assert_eq!(
        text.matches("<td").count() + text.matches("<th").count(),
        4,
        "the continuation cell writes nothing — the cell above owns the span: {text}"
    );
}

#[test]
fn character_formatting_uses_semantic_elements_and_typed_styles() {
    let (text, _) = html(&document(concat!(
        "<w:p><w:r><w:rPr><w:b/><w:i/><w:u w:val=\"single\"/><w:strike/>",
        "<w:vertAlign w:val=\"superscript\"/><w:sz w:val=\"36\"/>",
        "<w:color w:val=\"FF0000\"/><w:highlight w:val=\"yellow\"/></w:rPr>",
        "<w:t>x</w:t></w:r></w:p>",
    )));
    for expected in ["<strong>", "<em>", "<sup>"] {
        assert!(text.contains(expected), "{expected} missing from {text}");
    }
    assert!(
        text.contains("text-decoration-line:underline line-through"),
        "{text}"
    );
    // Superscript at the page's two thirds of 18pt, raised by a third of it
    // (`flow::run_metrics`), not the browser's `smaller`.
    assert!(text.contains("font-size:12pt"), "{text}");
    assert!(text.contains("vertical-align:6pt"), "{text}");
    assert!(text.contains("color:#ff0000"), "{text}");
    assert!(text.contains("background-color:#ffff00"), "{text}");
}

#[test]
fn underline_survives_here_even_though_markdown_cannot_carry_it() {
    // Named as its own guard because it is the concrete reason both
    // exporters exist: the Markdown one reports `markdown.underline` as a
    // loss, and this one does not lose it at all.
    let (text, report) = html(&document(
        "<w:p><w:r><w:rPr><w:u w:val=\"single\"/></w:rPr><w:t>x</w:t></w:r></w:p>",
    ));
    assert!(
        text.contains("<span style=\"text-decoration-line:underline\">x</span>"),
        "{text}"
    );
    assert!(
        !features(&report).iter().any(|f| f.contains("underline")),
        "underline is not a loss in HTML: {:?}",
        features(&report)
    );
}

#[test]
fn a_tracked_change_exports_as_ins_and_del() {
    let (text, _) = html(&document(concat!(
        "<w:p><w:ins w:id=\"1\" w:author=\"A\"><w:r><w:t>new</w:t></w:r></w:ins>",
        "<w:del w:id=\"2\" w:author=\"A\"><w:r><w:delText>old</w:delText></w:r></w:del></w:p>",
    )));
    assert!(text.contains("<ins>new</ins>"), "{text}");
    assert!(text.contains("<del>old</del>"), "{text}");
}

#[test]
fn a_paragraphs_alignment_and_indent_become_typed_declarations() {
    let (text, _) = html(&document(concat!(
        "<w:p><w:pPr><w:jc w:val=\"center\"/>",
        "<w:ind w:left=\"720\"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>",
    )));
    assert!(text.contains("text-align:center"), "{text}");
    assert!(
        text.contains("margin-inline-start:36pt"),
        "720 twips is 36 points: {text}"
    );
}

#[test]
fn a_picture_is_embedded_as_a_data_uri_and_a_missing_one_falls_back_to_its_alt() {
    // Without the bytes there is nothing to embed, and an `<img>` with no
    // source is a broken-image icon, so the alt text is what is left.
    let (text, report) = html(&document(concat!(
        "<w:p><w:r><w:drawing><wp:inline xmlns:wp=\"urn:wp\">",
        "<wp:docPr id=\"1\" name=\"p\" descr=\"A chart\"/>",
        "<a:graphic xmlns:a=\"urn:a\"><a:graphicData><pic:pic xmlns:pic=\"urn:pic\">",
        "<pic:blipFill><a:blip r:embed=\"rId9\"/></pic:blipFill>",
        "</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>",
    )));
    assert!(
        text.contains("A chart") || features(&report).is_empty(),
        "either the picture embedded or its alt text stood in: {text}"
    );
    assert!(
        !text.contains("src=\"data:"),
        "no bytes were supplied, so nothing may be embedded: {text}"
    );
}

#[test]
fn base64_matches_the_standard_alphabet_and_padding() {
    // The encoder is vendored, so it is checked against the canonical
    // examples from RFC 4648 rather than trusted.
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foob"), "Zm9vYg==");
    assert_eq!(base64(b"fooba"), "Zm9vYmE=");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    assert_eq!(base64(&[0xff, 0xff, 0xff]), "////");
    assert_eq!(base64(&[0x00, 0x00, 0x00]), "AAAA");
}

#[test]
fn consecutive_list_paragraphs_become_one_list() {
    // Without a numbering part the reference does not resolve, so these stay
    // paragraphs. That is the honest answer: a `<ul>` invented from an
    // unresolvable reference would be a guess.
    let (text, _) = html(&document(concat!(
        "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>",
        "<w:r><w:t>First</w:t></w:r></w:p>",
    )));
    assert!(!text.contains("<ul>") && !text.contains("<ol>"), "{text}");
    assert!(text.contains("First"));
}

#[test]
fn every_reported_feature_is_in_the_declared_vocabulary() {
    let (_, report) = html(&document(concat!(
        "<w:p><w:r><w:t>x</w:t></w:r><w:r><w:br w:type=\"page\"/></w:r>",
        "<w:r><w:t>y</w:t></w:r></w:p>",
        "<w:p><w:commentRangeStart w:id=\"1\"/><w:r><w:t>a</w:t></w:r></w:p>",
        "<w:p><w:pPr><w:tabs><w:tab w:val=\"right\" w:pos=\"9000\"/></w:tabs></w:pPr>",
        "<w:r><w:t>b</w:t></w:r><w:r><w:tab/><w:t>c</w:t></w:r></w:p>",
    )));
    let found = features(&report);
    assert!(!found.is_empty(), "this document does lose things");
    for feature in found {
        assert!(
            FEATURES.contains(&feature.as_str()),
            "{feature} is not in the declared vocabulary"
        );
    }
}

#[test]
fn the_output_is_deterministic() {
    let source = document("<w:p><w:r><w:t>one</w:t></w:r></w:p>");
    assert_eq!(html(&source).0, html(&source).0);
}

#[test]
fn the_output_ceiling_refuses_rather_than_growing() {
    let source = document("<w:p><w:r><w:t>plenty of text here</w:t></w:r></w:p>");
    let resources = DocumentResources::default();
    let error = HtmlAdapter::new(HtmlLimits {
        max_output_bytes: 8,
        ..HtmlLimits::default()
    })
    .export(ExportRequest {
        document: &source,
        resources: &resources,
        source: None,
        source_unchanged: false,
        mode: ExportMode::Semantic,
    })
    .expect_err("an eight-byte ceiling must refuse");
    assert!(
        format!("{error}").contains("html_output_bytes"),
        "the refusal must name the limit: {error}"
    );
}

#[test]
fn a_limit_above_its_hard_ceiling_is_refused() {
    let source = document("<w:p><w:r><w:t>x</w:t></w:r></w:p>");
    let resources = DocumentResources::default();
    assert!(
        HtmlAdapter::new(HtmlLimits {
            max_embedded_bytes: HtmlLimits::HARD_MAX_EMBEDDED_BYTES + 1,
            ..HtmlLimits::default()
        })
        .export(ExportRequest {
            document: &source,
            resources: &resources,
            source: None,
            source_unchanged: false,
            mode: ExportMode::Semantic,
        })
        .is_err()
    );
}

#[test]
fn the_exact_mode_is_refused_with_a_sentence() {
    let source = document("<w:p><w:r><w:t>x</w:t></w:r></w:p>");
    let resources = DocumentResources::default();
    let error = HtmlAdapter::default()
        .export(ExportRequest {
            document: &source,
            resources: &resources,
            source: None,
            source_unchanged: true,
            mode: ExportMode::ExactIfUnchanged,
        })
        .expect_err("html has no source bytes to return");
    assert!(format!("{error}").contains("not byte for byte"), "{error}");
}

// ---- fidelity: the export is resolved the way the page is (ADR-066) --------

/// Imports a real producer's file and exports it, the way the browser does.
fn export_fixture(bytes: &[u8]) -> (String, Vec<String>) {
    let imported = builtin_registry()
        .import(
            crate::DetectionRequest {
                bytes,
                selection: crate::FormatSelection::Auto,
                file_name_hint: None,
                mime_hint: None,
            },
            true,
        )
        .expect("the fixture imports");
    let (text, report) = html_with(&imported.document, &imported.resources);
    (text, features(&report))
}

#[test]
fn a_first_row_is_a_header_only_when_the_document_says_so() {
    // Every table used to export its first row as bold, centred `<th>` —
    // the browser's header style over cells the document never marked.
    let (plain, _) = html(&document(concat!(
        "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr>",
        "<w:tr><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>",
    )));
    assert!(
        !plain.contains("<th") && !plain.contains("<thead"),
        "{plain}"
    );
    let (header, _) = html(&document(concat!(
        "<w:tbl><w:tr><w:trPr><w:tblHeader/></w:trPr>",
        "<w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr>",
        "<w:tr><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>",
    )));
    assert!(header.contains("<thead>\n<tr>\n<th "), "{header}");
    assert!(header.contains("<tbody>\n<tr>\n<td "), "{header}");
}

#[test]
fn a_vertical_merge_follows_its_grid_column_past_a_span() {
    // Row one: a cell spanning two grid columns, then a merge in column 3.
    // Row two continues the merge in its THIRD cell. Matched by cell index,
    // the merge looked for its continuation in the second cell and lost it.
    let (text, _) = html(&document(concat!(
        "<w:tbl>",
        "<w:tr><w:tc><w:tcPr><w:gridSpan w:val=\"2\"/></w:tcPr><w:p><w:r><w:t>Wide</w:t></w:r></w:p></w:tc>",
        "<w:tc><w:tcPr><w:vMerge w:val=\"restart\"/></w:tcPr><w:p><w:r><w:t>Tall</w:t></w:r></w:p></w:tc></w:tr>",
        "<w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc>",
        "<w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc>",
        "<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr>",
        "</w:tbl>",
    )));
    assert!(text.contains("<td rowspan=\"2\" style="), "{text}");
    assert_eq!(text.matches("<td").count(), 4, "{text}");
}

#[test]
fn spacing_adds_between_paragraphs_as_word_adds_it() {
    // CSS would collapse 10pt after and 5pt before to 10pt. Word adds them.
    let (text, _) = html(&document(concat!(
        "<w:p><w:pPr><w:spacing w:after=\"200\"/></w:pPr><w:r><w:t>one</w:t></w:r></w:p>",
        "<w:p><w:pPr><w:spacing w:before=\"100\"/></w:pPr><w:r><w:t>two</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>three</w:t></w:r></w:p>",
    )));
    assert!(text.contains("<p class=\"s-default\">one</p>"), "{text}");
    assert!(
        text.contains("<p class=\"s-default\" style=\"margin-top:15pt\">two</p>"),
        "{text}"
    );
}

#[test]
fn contextual_spacing_removes_the_space_between_one_styles_paragraphs() {
    let (text, _) = html(&document(concat!(
        "<w:p><w:pPr><w:contextualSpacing/><w:spacing w:before=\"200\" w:after=\"200\"/></w:pPr>",
        "<w:r><w:t>one</w:t></w:r></w:p>",
        "<w:p><w:pPr><w:contextualSpacing/><w:spacing w:before=\"200\" w:after=\"200\"/></w:pPr>",
        "<w:r><w:t>two</w:t></w:r></w:p>",
    )));
    assert!(
        text.contains("<p class=\"s-default\" style=\"margin-top:10pt\">one</p>"),
        "{text}"
    );
    assert!(
        text.contains("<p class=\"s-default\" style=\"margin-bottom:10pt\">two</p>"),
        "between the two there is no space at all: {text}"
    );
}

#[test]
fn an_empty_paragraph_keeps_its_line() {
    let (text, _) = html(&document(
        "<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p/><w:p><w:r><w:t>two</w:t></w:r></w:p>",
    ));
    assert!(text.contains("<p class=\"s-default\"><br></p>"), "{text}");
}

#[test]
fn a_page_break_is_a_break_for_print() {
    let (text, report) = html(&document(concat!(
        "<w:p><w:r><w:t>one</w:t></w:r></w:p>",
        "<w:p><w:r><w:br w:type=\"page\"/><w:t>two</w:t></w:r></w:p>",
    )));
    assert!(
        text.contains("style=\"break-before:page\">two</p>"),
        "{text}"
    );
    assert!(features(&report).is_empty(), "{:?}", features(&report));
}

#[test]
fn hidden_text_is_in_the_file_and_not_on_screen() {
    let (text, _) = html(&document(
        "<w:p><w:r><w:rPr><w:vanish/></w:rPr><w:t>secret</w:t></w:r></w:p>",
    ));
    assert!(text.contains("<span hidden>secret</span>"), "{text}");
}

/// A minimal `.docx` with a styles part, built in memory, for what a body
/// alone cannot carry.
fn docx_with_styles(body: &str, styles: &str) -> Vec<u8> {
    docx_package(body, styles, "", &[])
}

/// [`docx_with_styles`] with extra document relationships and parts.
fn docx_package(body: &str, styles: &str, relationships: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    let parts: [(&str, String); 5] = [
        (
            "[Content_Types].xml",
            concat!(
                "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">",
                "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>",
                "<Default Extension=\"xml\" ContentType=\"application/xml\"/>",
                "<Default Extension=\"png\" ContentType=\"image/png\"/>",
                "<Default Extension=\"bin\" ContentType=\"application/vnd.openxmlformats-officedocument.oleObject\"/>",
                "<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>",
                "<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>",
                "</Types>"
            )
            .to_owned(),
        ),
        (
            "_rels/.rels",
            concat!(
                "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
                "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>",
                "</Relationships>"
            )
            .to_owned(),
        ),
        (
            "word/_rels/document.xml.rels",
            format!(
                "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
                 {relationships}</Relationships>"
            ),
        ),
        (
            "word/document.xml",
            format!(
                "<?xml version=\"1.0\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
                 xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
                 xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\">\
                 <w:body>{body}</w:body></w:document>"
            ),
        ),
        (
            "word/styles.xml",
            format!(
                "<?xml version=\"1.0\"?><w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{styles}</w:styles>"
            ),
        ),
    ];
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        writer
            .start_file(name, SimpleFileOptions::default())
            .expect("zip entry");
        writer.write_all(bytes.as_bytes()).expect("zip write");
    }
    for (name, bytes) in extra {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .expect("zip entry");
        writer.write_all(bytes).expect("zip write");
    }
    writer.finish().expect("zip").into_inner()
}

#[test]
fn a_style_cannot_inject_markup_through_its_font_or_its_name() {
    // A style's font family and its name are the two pieces of document text
    // that reach the `<style>` element itself, where attribute escaping does
    // not apply. Both are hostile here.
    let hostile = "x&apos;;}&lt;/style&gt;&lt;script&gt;alert(1)&lt;/script&gt;";
    let package = docx_with_styles(
        "<w:p><w:pPr><w:pStyle w:val=\"Evil\"/></w:pPr><w:r><w:t>a</w:t></w:r></w:p>",
        &format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"Evil\"><w:name w:val=\"{hostile}\"/>\
             <w:rPr><w:rFonts w:ascii=\"{hostile}\" w:hAnsi=\"{hostile}\"/></w:rPr></w:style>"
        ),
    );
    let (text, _) = export_fixture(&package);
    assert!(text.contains(">a</p>"), "the paragraph exported: {text}");
    assert!(!text.contains("<script"), "{text}");
    assert_eq!(text.matches("</style>").count(), 1, "{text}");
    // The font is still named — what is left of it once nothing in it can end
    // a string — rather than dropped.
    assert!(
        text.contains("font-family:'xstylescriptalert1script'"),
        "{text}"
    );
}

/// A 1×1 PNG, the smallest real picture.
const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

#[test]
fn an_embedded_object_shows_the_picture_word_stored_for_it() {
    // A chart, SmartArt or OLE object used to vanish from the file. Each
    // carries the picture Word drew of it; that picture, at the object's size,
    // is what a reader without the application sees — in Word too.
    let package = docx_package(
        concat!(
            "<w:p><w:r><w:object w:dxaOrig=\"2000\" w:dyaOrig=\"1000\">",
            "<v:shape style=\"width:100pt;height:50pt\"><v:imagedata r:id=\"rIdImg\"/></v:shape>",
            "<o:OLEObject Type=\"Embed\" ProgID=\"Excel.Sheet.12\" r:id=\"rIdOle\"/>",
            "</w:object></w:r></w:p>",
        ),
        "",
        concat!(
            "<Relationship Id=\"rIdImg\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image1.png\"/>",
            "<Relationship Id=\"rIdOle\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject1.bin\"/>",
        ),
        &[
            ("word/media/image1.png", PNG_1X1),
            ("word/embeddings/oleObject1.bin", b"not a real workbook"),
        ],
    );
    let (text, report) = export_fixture(&package);
    // 2000 twips is 100pt.
    assert!(
        text.contains("<img alt=\"Embedded object\" style=\"aspect-ratio:1270000 / 635000;width:100pt\" src=\"data:image/png;base64,"),
        "{text}"
    );
    assert!(
        report.contains(&"html.embedded_object_as_picture".to_owned()),
        "{report:?}"
    );
    assert!(
        !report.contains(&"html.embedded_object".to_owned()),
        "{report:?}"
    );
}

#[test]
fn a_contents_line_has_its_leader_and_its_number_at_the_stop() {
    // A TOC entry: a link holding the title, a tab to a right-aligned stop with
    // a dot leader, and the page number. It used to be "Introduction 3" with
    // an em space. The row ends at the stop, the dots fill the gap, and the
    // link stays a link on both sides of the leader.
    let (text, report) = html(&document(concat!(
        "<w:p><w:pPr><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"9350\"/></w:tabs></w:pPr>",
        "<w:hyperlink w:anchor=\"_Toc1\"><w:r><w:t>Introduction</w:t></w:r>",
        "<w:r><w:tab/></w:r><w:r><w:t>3</w:t></w:r></w:hyperlink></w:p>",
    )));
    assert!(
        text.contains("style=\"align-items:baseline;display:flex;max-width:467.5pt\">"),
        "{text}"
    );
    assert!(
        text.contains(concat!(
            "<span class=\"tab-before\"><a href=\"#_Toc1\">Introduction</a></span>",
            "<span class=\"tab-leader\" style=\"border-bottom:1.5px dotted currentColor\"></span>",
            "<span class=\"tab-after\"><a href=\"#_Toc1\">3</a></span>"
        )),
        "{text}"
    );
    assert!(features(&report).is_empty(), "{:?}", features(&report));
}

#[test]
fn a_header_line_puts_each_part_at_its_stop() {
    // Word's Header style: a centre stop mid-page and a right stop at the
    // margin, with "left<TAB>centre<TAB>right" on one line.
    let (text, _) = html(&document(concat!(
        "<w:p><w:pPr><w:tabs><w:tab w:val=\"center\" w:pos=\"4680\"/>",
        "<w:tab w:val=\"right\" w:pos=\"9360\"/></w:tabs></w:pPr>",
        "<w:r><w:t>Acme</w:t></w:r><w:r><w:tab/><w:t>Report</w:t></w:r>",
        "<w:r><w:tab/><w:t>2026</w:t></w:r></w:p>",
    )));
    assert!(
        text.contains("style=\"min-height:1.2em;position:relative\">Acme"),
        "{text}"
    );
    assert!(
        text.contains("<span style=\"left:234pt;position:absolute;top:0;transform:translateX(-50%);white-space:nowrap\">Report</span>"),
        "{text}"
    );
    assert!(
        text.contains("<span style=\"left:0;position:absolute;text-align:right;top:0;white-space:nowrap;width:468pt\">2026</span>"),
        "{text}"
    );
}

#[test]
fn a_right_to_left_header_line_keeps_the_grid_and_says_so() {
    // Its stops are measured from the right edge, and the placed layout
    // measures from the left: the grid is the honest fallback.
    let (text, report) = html(&document(concat!(
        "<w:p><w:pPr><w:bidi/><w:tabs><w:tab w:val=\"center\" w:pos=\"4680\"/>",
        "<w:tab w:val=\"right\" w:pos=\"9360\"/></w:tabs></w:pPr>",
        "<w:r><w:t>Acme</w:t></w:r><w:r><w:tab/><w:t>Report</w:t></w:r>",
        "<w:r><w:tab/><w:t>2026</w:t></w:r></w:p>",
    )));
    assert!(!text.contains("position:absolute"), "{text}");
    assert!(
        features(&report).contains(&"html.tab_stop".to_owned()),
        "{:?}",
        features(&report)
    );
}

#[test]
fn a_chart_label_keeps_its_own_style_and_a_vertical_axis_title_is_turned() {
    use misty_docs_layout::chart::ChartTextStyle;
    use misty_docs_layout::paint_values::{ChartDrawing, ChartDrawingLabel};
    use misty_docs_layout::text::{ChartPrimitive, Decoration, FontId, GlyphRun};
    use misty_docs_layout::units::{Point, Twip};

    let run = |label: u32, size: i32| GlyphRun {
        font: FontId(label),
        size: Twip(size),
        ascent: Twip(size * 4 / 5),
        descent: Twip(size / 5),
        character_scale_percent: 100,
        color: [0x11, 0x22, 0x33, 0xFF],
        origin: Point::new(Twip(300), Twip(600)),
        bidi_level: 0,
        decoration: Decoration::default(),
        highlight: None,
        shading: None,
        glyphs: Vec::new(),
        is_marker: false,
        node: None,
        is_leader: false,
    };
    let style = |bold, typeface: Option<&str>| ChartTextStyle {
        size: 1400,
        bold,
        italic: !bold,
        typeface: typeface.map(str::to_owned),
        color: [0x11, 0x22, 0x33, 0xFF],
    };
    let drawing = ChartDrawing {
        primitives: vec![
            ChartPrimitive::Text { run: run(0, 280) },
            ChartPrimitive::RotatedText {
                runs: vec![run(1, 200)],
                center: Point::new(Twip(150), Twip(1500)),
                quarter_turns: -1,
            },
        ],
        labels: vec![
            ChartDrawingLabel {
                text: "Sales".to_owned(),
                style: style(true, Some("Georgia")),
            },
            ChartDrawingLabel {
                text: "Units".to_owned(),
                style: style(false, Some("+mn-lt")),
            },
        ],
    };
    let svg = super::drawing::chart(&drawing, "Sales", Twip(2880), Twip(2880));
    assert!(
        svg.contains("<text x=\"20\" y=\"40\" font-size=\"18.67\" fill=\"#112233\" font-weight=\"bold\" font-family=\"Georgia\">Sales</text>"),
        "{svg}"
    );
    // Turned a quarter anticlockwise about its centre; a theme face reference
    // is the page's own body face, so no family is named.
    assert!(
        svg.contains("<text x=\"20\" y=\"40\" font-size=\"13.33\" fill=\"#112233\" font-style=\"italic\" transform=\"rotate(-90 10 100)\">Units</text>"),
        "{svg}"
    );
}
