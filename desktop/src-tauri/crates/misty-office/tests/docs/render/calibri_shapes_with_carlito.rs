use misty_office::docs::import::ImportConfig;
use misty_office::docs::import::ImportMode;
use misty_office::docs::import::import_package;
use misty_office::docs::layout::compose::compose_page;
use misty_office::docs::layout::display::PaintItem;
use misty_office::docs::layout::document_layout::paginate_document;
use misty_office::docs::layout::font_registry::DYNAMIC_FONT_BASE;
use misty_office::docs::layout::fonts::family_name;
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::ooxml::DocxPackage;
use misty_office::docs::ooxml::PackageLimits;
use std::collections::BTreeSet;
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
</Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

fn document_xml(family: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:r><w:rPr><w:rFonts w:ascii="{family}" w:hAnsi="{family}"/><w:sz w:val="22"/></w:rPr><w:t>The quick brown fox</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>
</w:body></w:document>"#
    )
}

fn package(document: &str) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buffer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("word/document.xml", document),
    ] {
        zip.start_file(name, options).expect("a fresh zip entry");
        zip.write_all(body.as_bytes()).expect("writing a zip entry");
    }
    zip.finish().expect("finishing the zip");
    buffer.into_inner()
}

fn painted_faces(family: &str) -> BTreeSet<&'static str> {
    let bytes = package(&document_xml(family));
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
    let page = pages.pages.first().expect("one page");
    compose_page(page)
        .items
        .iter()
        .filter_map(|item| match item {
            PaintItem::Glyphs { run } if run.font.0 >= DYNAMIC_FONT_BASE => Some("<host face>"),
            PaintItem::Glyphs { run } => Some(family_name(run.font).unwrap_or("<host face>")),
            _ => None,
        })
        .collect()
}

const EXPECTED: [(&str, &str); 5] = [
    ("Calibri", "Carlito"),
    ("Cambria", "Caladea"),
    ("Arial", "Liberation Sans"),
    ("Times New Roman", "Liberation Serif"),
    ("Courier New", "Liberation Mono"),
];

#[test]
fn a_calibri_run_is_never_painted_with_the_default_face() {
    for (requested, partner) in EXPECTED {
        let faces = painted_faces(requested);
        assert_eq!(faces.len(), 1, "{requested} paints one face, got {faces:?}");
        let face = *faces.iter().next().expect("one face");
        assert!(
            face == partner || face == "<host face>",
            "{requested} must paint with its metric-compatible partner \
             ({partner}) or with the host's own installed face — painting it \
             with {face} means substitution was not consulted, which is the \
             one thing that would change line breaking and the page count"
        );
    }
}
