// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use misty_office::docs::export::export_document_with_retained_parts;
use misty_office::docs::import::{CompatibilityEntry, ImportConfig, ImportMode, import_package};
use misty_office::docs::model::v1::{Document, StyleKind};
use misty_office::docs::ooxml::{DocxPackage, PackageLimits};
use quick_xml::Reader;
use quick_xml::events::Event;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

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
<Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/one" TargetMode="External"/>
</Relationships>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:style w:type="paragraph" w:styleId="AuthorVoice" w:customStyle="1"><w:name w:val="Author Voice"/></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style>
</w:styles>"#;

const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>
<w:p><w:pPr><w:pStyle w:val="AuthorVoice"/></w:pPr>
<w:hyperlink r:id="rId9" w:history="1"><w:r><w:t>customStyle history</w:t></w:r></w:hyperlink>
</w:p>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
<w:bookmarkStart w:id="1" w:name="target"/><w:bookmarkEnd w:id="1"/>
<w:hyperlink w:anchor="target"><w:r><w:t>plain</w:t></w:r></w:hyperlink>
</w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>
</w:body></w:document>"#;

fn package() -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buffer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS),
        ("word/document.xml", DOCUMENT),
        ("word/styles.xml", STYLES),
    ] {
        zip.start_file(name, options).expect("a fresh zip entry");
        zip.write_all(body.as_bytes()).expect("writing a zip entry");
    }
    zip.finish().expect("finishing the zip");
    buffer.into_inner()
}

struct Imported {
    document: Document,
    retained: misty_office::docs::import::RetainedParts,
    entries: Vec<CompatibilityEntry>,
}

fn import(bytes: &[u8]) -> Imported {
    let mut package =
        DocxPackage::open(bytes, PackageLimits::default()).expect("the package is admitted");
    let import = import_package(
        &mut package,
        ImportConfig {
            mode: ImportMode::Semantic,
            ..ImportConfig::default()
        },
    )
    .expect("the package imports");
    Imported {
        document: import.document,
        retained: import.retained_parts,
        entries: import.report.entries,
    }
}

fn write_back(imported: &Imported) -> Vec<u8> {
    export_document_with_retained_parts(&imported.document, &BTreeMap::new(), &imported.retained)
        .expect("the model is writable")
        .bytes
}

fn part(bytes: &[u8], suffix: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("a zip package");
    let name = archive
        .file_names()
        .map(|name| name.expect("a valid ZIP entry name").into_owned())
        .find(|name| name.ends_with(suffix))
        .unwrap_or_else(|| panic!("the package has a part ending {suffix}"));
    let mut body = Vec::new();
    archive
        .by_name(&name)
        .expect("a listed entry")
        .read_to_end(&mut body)
        .expect("a readable entry");
    body
}

fn flagged(xml: &[u8], local: &str, key: &[u8], flag: &[u8]) -> Vec<(String, Option<String>)> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut found = Vec::new();
    loop {
        let element = match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element) | Event::Empty(element)) => element,
            Ok(Event::Eof) => break,
            Ok(_) => continue,
            Err(error) => panic!("the part is well-formed XML: {error}"),
        };
        if element.local_name().as_ref() != local.as_bytes() {
            continue;
        }
        let mut id = None;
        let mut value = None;
        for attribute in element.attributes() {
            let attribute = attribute.expect("a well-formed attribute");
            let name = attribute.key.as_ref();
            if name == key {
                id = Some(String::from_utf8_lossy(attribute.value.as_ref()).into_owned());
            } else if name == flag {
                value = Some(String::from_utf8_lossy(attribute.value.as_ref()).into_owned());
            }
        }
        if let Some(id) = id {
            found.push((id, value));
        }
    }
    found
}

fn styles(bytes: &[u8]) -> Vec<(String, Option<String>)> {
    let xml = part(bytes, "styles.xml");
    let mut reader = Reader::from_reader(xml.as_slice());
    let mut buffer = Vec::new();
    let mut found = Vec::new();
    let mut open: Option<Option<String>> = None;
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) if element.local_name().as_ref() == b"style" => {
                open = Some(attribute_as_written(&element, b"w:customStyle"));
            }
            Ok(Event::Empty(element) | Event::Start(element))
                if element.local_name().as_ref() == b"name" =>
            {
                if let Some(flag) = open.clone()
                    && let Some(name) = attribute_as_written(&element, b"w:val")
                {
                    found.push((name, flag));
                }
            }
            Ok(Event::End(element)) if element.local_name().as_ref() == b"style" => open = None,
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => panic!("the styles part is well-formed XML: {error}"),
        }
    }
    found.sort();
    found
}

fn attribute_as_written(
    element: &quick_xml::events::BytesStart<'_>,
    name: &[u8],
) -> Option<String> {
    element.attributes().find_map(|attribute| {
        let attribute = attribute.expect("a well-formed attribute");
        (attribute.key.as_ref() == name)
            .then(|| String::from_utf8_lossy(attribute.value.as_ref()).into_owned())
    })
}

fn hyperlinks(bytes: &[u8]) -> Vec<(String, Option<String>)> {
    let body = part(bytes, "document.xml");
    let mut found = flagged(&body, "hyperlink", b"r:id", b"w:history");
    found.extend(flagged(&body, "hyperlink", b"w:anchor", b"w:history"));
    found.sort();
    found
}

fn finding_for<'a>(
    entries: &'a [CompatibilityEntry],
    element: &str,
    attribute: &str,
) -> Option<&'a CompatibilityEntry> {
    entries.iter().find(|entry| {
        entry.location.element.as_deref() == Some(element)
            && entry.location.attribute.as_deref() == Some(attribute)
    })
}

#[test]
fn the_probe_package_carries_one_flagged_and_one_unflagged_of_each() {
    assert_eq!(
        styles(&package()),
        vec![
            ("Author Voice".to_owned(), Some("1".to_owned())),
            ("heading 1".to_owned(), None),
        ],
        "one custom style and one built-in control"
    );
    assert_eq!(
        hyperlinks(&package()),
        vec![
            ("rId9".to_owned(), Some("1".to_owned())),
            ("target".to_owned(), None),
        ],
        "one hyperlink with `@w:history` and one without"
    );
}

#[test]
fn a_custom_style_is_marked_custom_in_the_model_and_a_builtin_is_not() {
    let imported = import(&package());
    let by_name: BTreeMap<&str, bool> = imported
        .document
        .definitions()
        .styles
        .iter()
        .filter(|(_, style)| style.kind == StyleKind::Paragraph)
        .filter_map(|(_, style)| Some((style.name.as_deref()?, style.custom_style)))
        .collect();
    assert_eq!(
        by_name.get("Author Voice"),
        Some(&true),
        "the author's style is marked custom; styles seen: {by_name:?}"
    );
    assert_eq!(
        by_name.get("heading 1"),
        Some(&false),
        "the built-in is not marked custom; styles seen: {by_name:?}"
    );
}

#[test]
fn the_custom_style_flag_survives_a_save() {
    let written = write_back(&import(&package()));
    assert_eq!(
        styles(&written),
        styles(&package()),
        "the written package's styles carry the same `@w:customStyle` the source's did"
    );
}

#[test]
fn a_second_save_keeps_the_custom_style_flag() {
    let once = write_back(&import(&package()));
    let twice = write_back(&import(&once));
    assert_eq!(
        styles(&twice),
        styles(&once),
        "re-importing and re-writing leaves `@w:customStyle` unchanged"
    );
}

#[test]
fn a_hyperlinks_history_flag_survives_a_save() {
    let imported = import(&package());
    assert!(
        finding_for(&imported.entries, "hyperlink", "history").is_none(),
        "a kept attribute is not a loss: {:?}",
        imported
            .entries
            .iter()
            .map(|entry| entry.feature.as_str())
            .collect::<Vec<_>>()
    );
    let written = write_back(&imported);
    let mut flags: Vec<Option<String>> = hyperlinks(&written)
        .into_iter()
        .map(|(_, history)| history)
        .collect();
    flags.sort();
    assert_eq!(
        flags,
        vec![None, Some("1".to_owned())],
        "the flagged link keeps `@w:history` and the other gains none"
    );
}

#[test]
fn the_probes_links_raise_no_hyperlink_finding() {
    let imported = import(&package());
    let about_links: Vec<_> = imported
        .entries
        .iter()
        .filter(|entry| entry.location.element.as_deref() == Some("hyperlink"))
        .collect();
    assert!(about_links.is_empty(), "{about_links:?}");
}
