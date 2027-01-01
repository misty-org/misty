// SPDX-License-Identifier: Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Write};

use misty_office::docs::export::export_document_with_retained_parts;
use misty_office::docs::import::{ImportConfig, ImportMode, import_package};
use misty_office::docs::model::v1::{BlockNode, Document, StyleKind, ThemeColor, ThemeColorRef};
use misty_office::docs::ooxml::{DocxPackage, PackageLimits};
use quick_xml::Reader;
use quick_xml::events::Event;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Clone, Debug, Eq, PartialEq)]
struct ThemedEdge {
    element: String,
    slot: Option<String>,
    tint: Option<String>,
    shade: Option<String>,
}

const EDGE_NAMES: [&str; 10] = [
    "top", "bottom", "left", "right", "start", "end", "insideH", "insideV", "bar", "between",
];

const THEME_ATTRS: [&[u8]; 3] = [b"w:themeColor", b"w:themeTint", b"w:themeShade"];

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
<Override PartName="/word/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
</Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DOCUMENT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>
</Relationships>"#;

const THEME: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Probe">
<a:themeElements>
<a:clrScheme name="Probe">
<a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
<a:dk2><a:srgbClr val="44546A"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2>
<a:accent1><a:srgbClr val="4472C4"/></a:accent1><a:accent2><a:srgbClr val="ED7D31"/></a:accent2>
<a:accent3><a:srgbClr val="A5A5A5"/></a:accent3><a:accent4><a:srgbClr val="FFC000"/></a:accent4>
<a:accent5><a:srgbClr val="5B9BD5"/></a:accent5><a:accent6><a:srgbClr val="70AD47"/></a:accent6>
<a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink>
</a:clrScheme>
<a:fontScheme name="Probe"><a:majorFont><a:latin typeface="Calibri Light"/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/></a:minorFont></a:fontScheme>
<a:fmtScheme name="Probe"/>
</a:themeElements>
</a:theme>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:style w:type="table" w:styleId="ThemedGrid"><w:name w:val="Themed Grid"/>
<w:tblPr><w:tblBorders>
<w:top w:val="single" w:sz="4" w:space="0" w:color="FFC000" w:themeColor="accent4"/>
<w:insideH w:val="single" w:sz="4" w:space="0" w:color="70AD47" w:themeColor="accent6" w:themeShade="BF"/>
</w:tblBorders></w:tblPr>
</w:style>
</w:styles>"#;

const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:pPr><w:pBdr>
<w:top w:val="single" w:sz="8" w:space="1" w:color="4472C4" w:themeColor="accent1" w:themeTint="99"/>
<w:bottom w:val="single" w:sz="8" w:space="1" w:color="000000" w:themeColor="text1"/>
</w:pBdr></w:pPr><w:r><w:t>themeColor accent1 themeTint themeShade</w:t></w:r></w:p>
<w:tbl><w:tblPr><w:tblStyle w:val="ThemedGrid"/></w:tblPr><w:tr><w:tc>
<w:tcPr><w:tcBorders>
<w:left w:val="single" w:sz="12" w:space="0" w:color="ED7D31" w:themeColor="accent2" w:themeShade="80"/>
</w:tcBorders></w:tcPr>
<w:p><w:r><w:t>cell</w:t></w:r></w:p>
</w:tc></w:tr></w:tbl>
<w:p><w:pPr><w:pBdr>
<w:right w:val="single" w:sz="8" w:space="1" w:color="7F7F7F"/>
</w:pBdr></w:pPr><w:r><w:t>plain</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>
</w:body></w:document>"#;

fn expected() -> Vec<ThemedEdge> {
    [
        ("w:top", Some("accent1"), Some("99"), None),
        ("w:bottom", Some("text1"), None, None),
        ("w:left", Some("accent2"), None, Some("80")),
        ("w:right", None, None, None),
        ("w:top", Some("accent4"), None, None),
        ("w:insideH", Some("accent6"), None, Some("BF")),
    ]
    .into_iter()
    .map(|(element, slot, tint, shade)| ThemedEdge {
        element: element.to_owned(),
        slot: slot.map(str::to_owned),
        tint: tint.map(str::to_owned),
        shade: shade.map(str::to_owned),
    })
    .collect()
}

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
        ("word/theme/theme1.xml", THEME),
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
    }
}

fn write_back(imported: &Imported) -> Vec<u8> {
    export_document_with_retained_parts(&imported.document, &BTreeMap::new(), &imported.retained)
        .expect("the model is writable")
        .bytes
}

fn themed_edges(bytes: &[u8]) -> Vec<ThemedEdge> {
    let mut found = Vec::new();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("a zip package");
    let mut names: Vec<String> = archive
        .file_names()
        .map(|name| name.expect("a valid ZIP entry name").into_owned())
        .collect();
    names.sort();
    names.sort_by_key(|name| !name.ends_with("document.xml"));
    for name in names {
        if !name.ends_with(".xml") {
            continue;
        }
        let mut part = Vec::new();
        {
            use std::io::Read;
            archive
                .by_name(&name)
                .expect("a listed entry")
                .read_to_end(&mut part)
                .expect("a readable entry");
        }
        let mut reader = Reader::from_reader(part.as_slice());
        let mut buffer = Vec::new();
        loop {
            let element = match reader.read_event_into(&mut buffer) {
                Ok(Event::Start(element)) => element,
                Ok(Event::Empty(element)) => element,
                Ok(Event::Eof) => break,
                Ok(_) => continue,
                Err(error) => panic!("the written {name} is well-formed XML: {error}"),
            };
            let written = String::from_utf8_lossy(element.name().as_ref()).into_owned();
            let local = String::from_utf8_lossy(element.local_name().as_ref()).into_owned();
            if !EDGE_NAMES.contains(&local.as_str()) {
                continue;
            }
            let mut values: [Option<String>; 3] = [None, None, None];
            let mut is_edge = false;
            for attribute in element.attributes() {
                let attribute = attribute.expect("a well-formed attribute");
                let key = attribute.key.as_ref().to_vec();
                if key == b"w:val" {
                    is_edge = true;
                }
                if let Some(index) = THEME_ATTRS
                    .iter()
                    .position(|probe| *probe == key.as_slice())
                {
                    values[index] =
                        Some(String::from_utf8_lossy(attribute.value.as_ref()).into_owned());
                }
            }
            if !is_edge && values.iter().all(Option::is_none) {
                continue;
            }
            let [slot, tint, shade] = values;
            found.push(ThemedEdge {
                element: written,
                slot,
                tint,
                shade,
            });
        }
    }
    found
}

#[test]
fn the_probe_package_carries_the_themed_edges_this_file_pins() {
    assert_eq!(
        themed_edges(&package()),
        expected(),
        "the probe's themed border edges, walked by element and attribute name"
    );
}

#[test]
fn a_themed_border_reaches_the_model_on_both_the_body_and_styles_paths() {
    let imported = import(&package());
    let document = &imported.document;

    let borders = document
        .body()
        .iter()
        .find_map(|block| match block {
            BlockNode::Paragraph(paragraph) => paragraph.properties.borders.top.as_ref(),
            _ => None,
        })
        .expect("the first paragraph carries a top border");
    assert_eq!(
        borders.theme_color,
        Some(ThemeColor {
            slot: ThemeColorRef::Accent1,
            theme_tint: Some(0x99),
            theme_shade: None,
        }),
        "the body parser carries the slot and its tint"
    );
    assert!(
        borders.color.is_some(),
        "the concrete `w:color` fallback is kept beside the reference, not replaced by it"
    );

    let style = document
        .definitions()
        .styles
        .iter()
        .map(|(_, style)| style)
        .find(|style| style.kind == StyleKind::Table)
        .expect("the table style imported");
    let table = style.table.as_ref().expect("the style carries tblPr");
    assert_eq!(
        table.borders.top.as_ref().and_then(|e| e.theme_color),
        Some(ThemeColor {
            slot: ThemeColorRef::Accent4,
            theme_tint: None,
            theme_shade: None,
        }),
        "the styles parser carries the slot"
    );
    assert_eq!(
        table
            .borders
            .inside_h
            .as_ref()
            .and_then(|e| e.theme_color)
            .and_then(|theme| theme.theme_shade),
        Some(0xBF),
        "the styles parser carries the shade"
    );
}

fn canonical(edges: Vec<ThemedEdge>) -> Vec<ThemedEdge> {
    edges
        .into_iter()
        .map(|edge| ThemedEdge {
            element: match edge.element.as_str() {
                "w:left" => "w:start".to_owned(),
                "w:right" => "w:end".to_owned(),
                _ => edge.element,
            },
            slot: edge.slot.map(|slot| {
                match slot.as_str() {
                    "text1" => "dark1",
                    "background1" => "light1",
                    "text2" => "dark2",
                    "background2" => "light2",
                    other => other,
                }
                .to_owned()
            }),
            ..edge
        })
        .collect()
}

#[test]
fn every_themed_border_edge_survives_a_save() {
    let imported = import(&package());
    let written = write_back(&imported);
    assert_eq!(
        canonical(themed_edges(&written)),
        canonical(themed_edges(&package())),
        "the written package's themed border edges match the source's, slot and \
         tint/shade alike"
    );
}

#[test]
fn a_second_save_is_a_fixed_point() {
    let once = write_back(&import(&package()));
    let twice = write_back(&import(&once));
    assert_eq!(
        themed_edges(&twice),
        themed_edges(&once),
        "re-importing and re-writing leaves the themed edges unchanged"
    );
}

#[test]
fn the_theme_attributes_are_w_qualified_as_written() {
    let written = write_back(&import(&package()));
    let mut archive = zip::ZipArchive::new(Cursor::new(written)).expect("a zip package");
    let names: Vec<String> = archive
        .file_names()
        .map(|name| name.expect("a valid ZIP entry name").into_owned())
        .collect();
    let mut keys: BTreeSet<String> = BTreeSet::new();
    for name in names {
        if !name.ends_with("document.xml") && !name.ends_with("styles.xml") {
            continue;
        }
        let mut part = Vec::new();
        {
            use std::io::Read;
            archive
                .by_name(&name)
                .expect("a listed entry")
                .read_to_end(&mut part)
                .expect("a readable entry");
        }
        let mut reader = Reader::from_reader(part.as_slice());
        let mut buffer = Vec::new();
        loop {
            let element = match reader.read_event_into(&mut buffer) {
                Ok(Event::Start(element) | Event::Empty(element)) => element,
                Ok(Event::Eof) => break,
                Ok(_) => continue,
                Err(error) => panic!("the written {name} is well-formed XML: {error}"),
            };
            for attribute in element.attributes() {
                let attribute = attribute.expect("a well-formed attribute");
                let local =
                    String::from_utf8_lossy(attribute.key.local_name().as_ref()).into_owned();
                if matches!(local.as_str(), "themeColor" | "themeTint" | "themeShade") {
                    keys.insert(String::from_utf8_lossy(attribute.key.as_ref()).into_owned());
                }
            }
        }
    }
    assert_eq!(
        keys,
        ["w:themeColor", "w:themeShade", "w:themeTint"]
            .iter()
            .map(|key| (*key).to_owned())
            .collect::<BTreeSet<_>>(),
        "the three theme attributes are written `w:`-qualified and nothing else is"
    );
}
