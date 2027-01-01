use std::io::{Cursor, Write};

use crate::docs::model::v1::{
    Alignment, BlockNode, Color, DashStyle, Fill, GradientKind, GradientStop, GroupChild,
    HorizontalAnchor, HorizontalPosition, InlineNode, RgbColor, Rgba, ShapeGeometry, ShapeStroke,
    StyleKind, VerticalAnchor, VerticalPosition, WrapMode,
};
use crate::docs::package::CancellationToken;
use zip::CompressionMethod;
use zip::write::{FullFileOptions, ZipWriter};

use crate::docs::odf::{
    CONTENT_PART, MANIFEST_PART, MIMETYPE_PART, ODT_MIME, OdfError, OdfExportLimits,
    OdfImportLimits, OdfPackageLimits, OdfVersion, OdtPackage, RetainedPart, STYLES_PART,
    write_odt, write_odt_with_retained_parts,
};

const CONTENT: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content
 xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
 xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
 office:version="1.4"><office:body><office:text><text:p>Hello ODT</text:p></office:text></office:body></office:document-content>"#;

#[derive(Clone)]
struct Entry {
    name: &'static str,
    bytes: Vec<u8>,
    compression: CompressionMethod,
    local_extra: bool,
}

fn manifest(version: &str, root_mime: &str, content_extra: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="{version}">
  <m:file-entry m:media-type="{root_mime}" m:full-path="/" m:version="{version}"/>
  <m:file-entry m:full-path="content.xml" m:media-type="text/xml">{content_extra}</m:file-entry>
</m:manifest>"#
    )
    .into_bytes()
}

fn minimal_entries(version: &str) -> Vec<Entry> {
    vec![
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest(version, ODT_MIME, ""),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: CONTENT.to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ]
}

fn package(entries: &[Entry]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for entry in entries {
        let mut options = FullFileOptions::default().compression_method(entry.compression);
        if entry.local_extra {
            options.add_extra_field(0xcaff, b"odf", false).unwrap();
        }
        writer.start_file(entry.name, options).unwrap();
        writer.write_all(&entry.bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn odf_1_2_through_1_4_are_admitted_deterministically() {
    for (version, expected) in [
        ("1.2", OdfVersion::V1_2),
        ("1.3", OdfVersion::V1_3),
        ("1.4", OdfVersion::V1_4),
    ] {
        let bytes = package(&minimal_entries(version));
        let mut odt = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
        assert_eq!(odt.version(), expected);
        assert_eq!(odt.version().as_str(), version);
        assert_eq!(odt.read_part(CONTENT_PART).unwrap(), CONTENT);
        assert_eq!(
            odt.manifest_entries()
                .iter()
                .map(|entry| entry.full_path.as_str())
                .collect::<Vec<_>>(),
            vec!["/", CONTENT_PART]
        );
        assert!(!odt.has_signatures());
        if expected == OdfVersion::V1_4 {
            let imported = odt.import_document(OdfImportLimits::default()).unwrap();
            assert_eq!(imported.document.body().len(), 1);
        }
    }
}

#[test]
fn named_character_style_round_trips_as_referenced_identity() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.4"><office:body><office:text><text:p><text:span text:style-name="Emphasis">styled</text:span></text:p></office:text></office:body></office:document-content>"#;
    let styles = br##"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:styles><style:style style:name="Emphasis" style:family="text"><style:text-properties fo:font-weight="bold" fo:color="#112233"/></style:style></office:styles></office:document-styles>"##;
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/><m:file-entry m:full-path="styles.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let entries = vec![
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content.to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: STYLES_PART,
            bytes: styles.to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ];
    let bytes = package(&entries);
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    assert!(imported.report.entries.is_empty());

    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Run(run) = &paragraph.inlines[0] else {
        panic!("run")
    };
    let style_ref = run.properties.style_ref.expect("run style ref");
    assert_eq!(run.properties.bold, None);
    let style = imported
        .document
        .definitions()
        .styles
        .get(&style_ref)
        .expect("style def");
    assert_eq!(style.kind, StyleKind::Character);
    assert_eq!(style.name.as_deref(), Some("Emphasis"));

    let export = write_odt(&imported.document, OdfExportLimits::default()).unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let styles_out = String::from_utf8(out.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(styles_out.contains(
        r##"<style:style style:family="text" style:name="Emphasis"><style:text-properties fo:font-weight="bold" fo:color="#112233"/></style:style>"##
    ));
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"<text:span text:style-name="Emphasis">styled</text:span>"#));
    assert!(!content_out.contains(r#"text:style-name="T_"#));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let reexported = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
    assert_eq!(reexported.bytes, export.bytes);
}

#[test]
fn named_style_name_in_run_style_namespace_does_not_collide() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="AutoBold" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style></office:automatic-styles><office:body><office:text><text:p><text:span text:style-name="T_b1_in_un_sn_cn_zn">named</text:span><text:span text:style-name="AutoBold">bold</text:span></text:p></office:text></office:body></office:document-content>"#;
    let styles = br##"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:styles><style:style style:name="T_b1_in_un_sn_cn_zn" style:family="text"><style:text-properties fo:font-style="italic"/></style:style></office:styles></office:document-styles>"##;
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/><m:file-entry m:full-path="styles.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let entries = vec![
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content.to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: STYLES_PART,
            bytes: styles.to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ];
    let bytes = package(&entries);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();

    let assert_distinct = |document: &crate::docs::model::v1::Document| {
        let BlockNode::Paragraph(paragraph) = &document.body()[0] else {
            panic!("paragraph")
        };
        let InlineNode::Run(named) = &paragraph.inlines[0] else {
            panic!("named run")
        };
        let style = document
            .definitions()
            .styles
            .get(&named.properties.style_ref.expect("named run style ref"))
            .expect("named style def");
        assert_eq!(style.run.as_ref().and_then(|run| run.italic), Some(true));
        assert_eq!(named.properties.bold, None);
        let InlineNode::Run(bold) = &paragraph.inlines[1] else {
            panic!("bold run")
        };
        assert_eq!(bold.properties.bold, Some(true));
        assert_eq!(bold.properties.style_ref, None);
    };
    assert_distinct(&imported.document);

    let export = write_odt(&imported.document, OdfExportLimits::default()).unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let styles_out = String::from_utf8(out.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(!styles_out.contains(r#"style:name="T_b1_in_un_sn_cn_zn""#));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_distinct(&reopened.document);
    let reexported = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
    assert_eq!(reexported.bytes, export.bytes);
}

fn package_content_and_styles(content: &[u8], styles: &[u8]) -> Vec<u8> {
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/><m:file-entry m:full-path="styles.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content.to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: STYLES_PART,
            bytes: styles.to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ])
}

#[test]
fn named_paragraph_style_round_trips_as_referenced_identity() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.4"><office:body><office:text><text:p text:style-name="Quote">quoted</text:p></office:text></office:body></office:document-content>"#;
    let styles = br##"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:styles><style:style style:name="Quote" style:family="paragraph"><style:paragraph-properties fo:text-align="end"/></style:style></office:styles></office:document-styles>"##;
    let bytes = package_content_and_styles(content, styles);
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    assert!(imported.report.entries.is_empty());

    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    assert_eq!(paragraph.properties.alignment, None);
    let style = imported
        .document
        .definitions()
        .styles
        .get(&paragraph.properties.style_ref.expect("paragraph style ref"))
        .expect("paragraph style def");
    assert_eq!(style.kind, StyleKind::Paragraph);
    assert_eq!(style.name.as_deref(), Some("Quote"));

    let export = write_odt(&imported.document, OdfExportLimits::default()).unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let styles_out = String::from_utf8(out.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(styles_out.contains(
        r#"<style:style style:family="paragraph" style:name="Quote"><style:paragraph-properties fo:text-align="end"/></style:style>"#
    ));
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"<text:p text:style-name="Quote">quoted</text:p>"#));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let reexported = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
    assert_eq!(reexported.bytes, export.bytes);
}

#[test]
fn named_paragraph_style_name_in_automatic_namespace_does_not_collide() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="AutoCenter" style:family="paragraph"><style:paragraph-properties fo:text-align="center"/></style:style></office:automatic-styles><office:body><office:text><text:p text:style-name="P_center">named</text:p><text:p text:style-name="AutoCenter">centered</text:p></office:text></office:body></office:document-content>"#;
    let styles = br##"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:styles><style:style style:name="P_center" style:family="paragraph"><style:paragraph-properties fo:text-align="end"/></style:style></office:styles></office:document-styles>"##;
    let bytes = package_content_and_styles(content, styles);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();

    let assert_distinct = |document: &crate::docs::model::v1::Document| {
        let BlockNode::Paragraph(named) = &document.body()[0] else {
            panic!("named paragraph")
        };
        let style = document
            .definitions()
            .styles
            .get(&named.properties.style_ref.expect("paragraph style ref"))
            .expect("paragraph style def");
        assert_eq!(
            style
                .paragraph
                .as_ref()
                .and_then(|properties| properties.alignment),
            Some(Alignment::End)
        );
        assert_eq!(named.properties.alignment, None);
        let BlockNode::Paragraph(direct) = &document.body()[1] else {
            panic!("direct paragraph")
        };
        assert_eq!(direct.properties.alignment, Some(Alignment::Center));
        assert_eq!(direct.properties.style_ref, None);
    };
    assert_distinct(&imported.document);

    let export = write_odt(&imported.document, OdfExportLimits::default()).unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let styles_out = String::from_utf8(out.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(!styles_out.contains(r#"style:name="P_center""#));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_distinct(&reopened.document);
    let reexported = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
    assert_eq!(reexported.bytes, export.bytes);
}

#[test]
fn named_styles_part_and_parent_chain_apply_to_content() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.4"><office:body><office:text><text:p text:style-name="PChild"><text:span text:style-name="TChild">named</text:span></text:p></office:text></office:body></office:document-content>"#;
    let styles = br##"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:styles><style:style style:name="PBase" style:family="paragraph"><style:paragraph-properties fo:text-align="end"/></style:style><style:style style:name="PChild" style:family="paragraph" style:parent-style-name="PBase"/><style:style style:name="TBase" style:family="text"><style:text-properties fo:font-weight="bold" fo:color="#123456"/></style:style><style:style style:name="TMid" style:family="text" style:parent-style-name="TBase"><style:text-properties fo:font-style="italic"/></style:style><style:style style:name="TChild" style:family="text" style:parent-style-name="TMid"><style:text-properties style:text-underline-style="none"/></style:style></office:styles></office:document-styles>"##;
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/><m:file-entry m:full-path="styles.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let entries = vec![
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content.to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: STYLES_PART,
            bytes: styles.to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ];
    let bytes = package(&entries);
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    assert!(imported.report.entries.is_empty());
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    assert_eq!(paragraph.properties.alignment, None);
    let paragraph_style = imported
        .document
        .definitions()
        .styles
        .get(&paragraph.properties.style_ref.expect("paragraph style ref"))
        .expect("paragraph style def");
    assert_eq!(paragraph_style.kind, StyleKind::Paragraph);
    assert_eq!(
        paragraph_style
            .paragraph
            .as_ref()
            .and_then(|properties| properties.alignment),
        Some(Alignment::End)
    );
    let InlineNode::Run(run) = &paragraph.inlines[0] else {
        panic!("run")
    };
    assert_eq!(run.properties.bold, None);
    assert_eq!(run.properties.italic, None);
    assert_eq!(run.properties.underline, None);
    assert_eq!(run.properties.color, None);
    let style = imported
        .document
        .definitions()
        .styles
        .get(&run.properties.style_ref.expect("run style ref"))
        .expect("style def");
    let style_run = style.run.as_ref().expect("style run props");
    assert_eq!(style_run.bold, Some(true));
    assert_eq!(style_run.italic, Some(true));
    assert_eq!(style_run.underline, Some(false));
    assert_eq!(
        style_run.color,
        Some(Color::Rgb(RgbColor {
            r: 0x12,
            g: 0x34,
            b: 0x56,
        }))
    );

    let error = package
        .import_document(OdfImportLimits {
            max_styles_bytes: 8,
            ..OdfImportLimits::default()
        })
        .unwrap_err();
    assert!(matches!(
        error,
        OdfError::LimitExceeded {
            limit: "odf_styles_bytes",
            ..
        }
    ));
}

const STYLES_PREFIX: &str = r#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.4"><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm" style:print-orientation="portrait"/></style:page-layout></office:automatic-styles>"#;

fn styles_with_master(master_body: &str) -> Vec<u8> {
    format!("{STYLES_PREFIX}{master_body}</office:document-styles>").into_bytes()
}

fn package_with_styles(styles: Vec<u8>) -> Vec<u8> {
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/><m:file-entry m:full-path="styles.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: CONTENT.to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: STYLES_PART,
            bytes: styles,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ])
}

#[test]
fn master_page_header_and_footer_are_imported_deterministically() {
    let styles = styles_with_master(
        r#"<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Header text</text:p></style:header><style:footer><text:p>Footer<text:tab/>Right</text:p></style:footer></style:master-page></office:master-styles>"#,
    );
    let bytes = package_with_styles(styles);
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();

    imported.document.validate().unwrap();
    assert!(
        !imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature.starts_with("odf.master-page")),
        "plain header/footer content should not degrade: {:?}",
        imported.report.entries
    );

    let section = &imported.document.definitions().sections[0];
    assert_eq!(section.headers.len(), 1);
    assert_eq!(section.footers.len(), 1);
    let header_ref = section.headers[0];
    let footer_ref = section.footers[0];
    assert_eq!(
        header_ref.kind,
        crate::docs::model::v1::HeaderFooterKind::Default
    );
    assert_eq!(
        footer_ref.kind,
        crate::docs::model::v1::HeaderFooterKind::Default
    );

    let header = imported
        .document
        .definitions()
        .headers
        .get(&header_ref.reference)
        .expect("header definition");
    let BlockNode::Paragraph(paragraph) = &header.blocks[0] else {
        panic!("header paragraph")
    };
    let InlineNode::Run(run) = &paragraph.inlines[0] else {
        panic!("header run")
    };
    assert_eq!(run.text, "Header text");

    let footer = imported
        .document
        .definitions()
        .footers
        .get(&footer_ref.reference)
        .expect("footer definition");
    let BlockNode::Paragraph(paragraph) = &footer.blocks[0] else {
        panic!("footer paragraph")
    };
    assert!(matches!(paragraph.inlines[1], InlineNode::Tab(_)));

    let again = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    assert_eq!(imported, again);
}

#[test]
fn even_page_header_maps_to_even_kind() {
    let styles = styles_with_master(
        r#"<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Odd</text:p></style:header><style:header-left><text:p>Even</text:p></style:header-left></style:master-page></office:master-styles>"#,
    );
    let bytes = package_with_styles(styles);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    imported.document.validate().unwrap();

    let section = &imported.document.definitions().sections[0];
    assert_eq!(section.headers.len(), 2);
    let kinds: Vec<_> = section
        .headers
        .iter()
        .map(|reference| reference.kind)
        .collect();
    assert!(kinds.contains(&crate::docs::model::v1::HeaderFooterKind::Default));
    assert!(kinds.contains(&crate::docs::model::v1::HeaderFooterKind::Even));
    assert_ne!(section.headers[0].reference, section.headers[1].reference);
    assert!(
        imported
            .document
            .definitions()
            .settings
            .even_and_odd_headers
    );
}

#[test]
fn unsupported_header_content_is_reported_not_dropped_silently() {
    let styles = styles_with_master(
        r#"<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p><text:span text:style-name="Bold">Title</text:span></text:p></style:header><style:header-first><text:p>First</text:p></style:header-first></style:master-page></office:master-styles>"#,
    );
    let bytes = package_with_styles(styles);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    imported.document.validate().unwrap();

    let header = &imported.document.definitions().sections[0].headers[0];
    let header = imported
        .document
        .definitions()
        .headers
        .get(&header.reference)
        .unwrap();
    let BlockNode::Paragraph(paragraph) = &header.blocks[0] else {
        panic!("paragraph")
    };
    let InlineNode::Run(run) = &paragraph.inlines[0] else {
        panic!("run")
    };
    assert_eq!(run.text, "Title");
    assert!(run.properties.bold.is_none());

    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.master-page.first-page-region")
    );
}

#[test]
fn oversized_header_content_fails_closed() {
    let styles = styles_with_master(
        r#"<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>a</text:p><text:p>b</text:p></style:header></style:master-page></office:master-styles>"#,
    );
    let bytes = package_with_styles(styles);
    let error = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits {
            max_paragraphs: 1,
            ..OdfImportLimits::default()
        })
        .unwrap_err();
    assert!(matches!(
        error,
        OdfError::LimitExceeded {
            limit: "odf_content_paragraphs",
            ..
        }
    ));
}

#[test]
fn master_page_round_trips_as_a_byte_and_semantic_fixed_point() {
    let styles = styles_with_master(
        r#"<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Header</text:p></style:header><style:header-left><text:p>Even</text:p></style:header-left><style:footer><text:p>Page<text:tab/>1</text:p></style:footer></style:master-page></office:master-styles>"#,
    );
    let bytes = package_with_styles(styles);
    let document = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap()
        .document;

    let first =
        crate::docs::odf::write_odt(&document, crate::docs::odf::OdfExportLimits::default())
            .unwrap();
    let second =
        crate::docs::odf::write_odt(&document, crate::docs::odf::OdfExportLimits::default())
            .unwrap();
    assert_eq!(first.bytes, second.bytes);
    let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
    let styles_out = String::from_utf8(package.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(
        styles_out
            .contains(r#"<style:master-page style:name="Standard" style:page-layout-name="pm1">"#)
    );
    assert!(styles_out.contains("<style:header><text:p>Header</text:p></style:header>"));
    assert!(styles_out.contains("<style:header-left><text:p>Even</text:p></style:header-left>"));
    assert!(styles_out.contains("<style:footer><text:p>Page<text:tab/>1</text:p></style:footer>"));
    let content_out = String::from_utf8(package.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(!content_out.contains("Header"));

    let reopened = package.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, document);
    let reexported = crate::docs::odf::write_odt(
        &reopened.document,
        crate::docs::odf::OdfExportLimits::default(),
    )
    .unwrap();
    assert_eq!(reexported.bytes, first.bytes);
}

#[test]
fn a_footer_page_number_round_trips_through_styles_xml() {
    let styles = styles_with_master(
        r#"<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:footer><text:p>Page <text:page-number text:select-page="current">3</text:page-number></text:p></style:footer></style:master-page></office:master-styles>"#,
    );
    let bytes = package_with_styles(styles);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    imported.document.validate().unwrap();
    let reference = imported.document.definitions().sections[0].footers[0].reference;
    let footer = imported
        .document
        .definitions()
        .footers
        .get(&reference)
        .expect("footer");
    let BlockNode::Paragraph(paragraph) = &footer.blocks[0] else {
        panic!("footer paragraph")
    };
    assert!(
        paragraph.inlines.iter().any(|inline| matches!(
            inline,
            InlineNode::Field(field) if field.kind == crate::docs::model::v1::FieldKind::Page
        )),
        "the page number imports as a PAGE field: {:?}",
        paragraph.inlines
    );

    let first = crate::docs::odf::write_odt(
        &imported.document,
        crate::docs::odf::OdfExportLimits::default(),
    )
    .unwrap();
    let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
    let styles_out = String::from_utf8(package.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(styles_out.contains("<text:page-number/>"), "{styles_out}");
    let reopened = package.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document, "semantic fixed point");
    let again = crate::docs::odf::write_odt(
        &reopened.document,
        crate::docs::odf::OdfExportLimits::default(),
    )
    .unwrap();
    assert_eq!(again.bytes, first.bytes, "byte fixed point");
}

#[test]
fn a_header_imports_formatting_tables_links_and_pictures_through_the_body_pipeline() {
    let styles = br#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.4"><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm" style:print-orientation="portrait"/></style:page-layout><style:style style:name="MT1" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p><text:span text:style-name="MT1">Acme</text:span> <text:a xlink:type="simple" xlink:href="https://example.org/">site</text:a><draw:frame svg:width="2cm" svg:height="1cm"><draw:image xlink:href="Pictures/logo.png"/></draw:frame></text:p><table:table><table:table-column/><table:table-row><table:table-cell><text:p>cell</text:p></table:table-cell></table:table-row></table:table></style:header></style:master-page></office:master-styles></office:document-styles>"#
    .to_vec();
    let bytes = package_with_styles(styles);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    imported.document.validate().unwrap();
    assert!(
        !imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.master-page.bounded-fallback"),
        "the region went through the body's pipeline: {:?}",
        imported.report.entries
    );
    let reference = imported.document.definitions().sections[0].headers[0].reference;
    let header = imported
        .document
        .definitions()
        .headers
        .get(&reference)
        .expect("header");
    let BlockNode::Paragraph(paragraph) = &header.blocks[0] else {
        panic!("the header starts with a paragraph")
    };
    let bold = paragraph.inlines.iter().any(|inline| {
        matches!(inline, InlineNode::Run(run) if run.text == "Acme" && run.properties.bold == Some(true))
    });
    assert!(bold, "the span's style is applied: {:?}", paragraph.inlines);
    let link = paragraph.inlines.iter().any(|inline| {
        matches!(inline, InlineNode::Hyperlink(link)
            if format!("{:?}", link.target).contains("https://example.org/"))
    });
    assert!(
        link,
        "the hyperlink keeps its target: {:?}",
        paragraph.inlines
    );
    let picture = paragraph
        .inlines
        .iter()
        .any(|inline| matches!(inline, InlineNode::Drawing(_)));
    assert!(picture, "the logo is a drawing: {:?}", paragraph.inlines);
    assert!(
        imported
            .document
            .definitions()
            .media
            .iter()
            .any(|(_, media)| media.part_name == "Pictures/logo.png"),
        "and its picture is registered in the document's media"
    );
    assert!(
        header
            .blocks
            .iter()
            .any(|block| matches!(block, BlockNode::Table(_))),
        "the table is a table"
    );
}

#[test]
fn identical_header_and_even_header_do_not_collide() {
    let styles = styles_with_master(
        r#"<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Draft</text:p></style:header><style:header-left><text:p>Draft</text:p></style:header-left></style:master-page></office:master-styles>"#,
    );
    let bytes = package_with_styles(styles);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    imported.document.validate().unwrap();
    assert_eq!(imported.document.definitions().headers.len(), 2);
}

fn master_styles_block(styles_xml: &str) -> &str {
    styles_xml
        .split("<office:master-styles>")
        .nth(1)
        .and_then(|rest| rest.split("</office:master-styles>").next())
        .expect("master-styles block")
}

fn assert_every_master_prefix_is_declared(styles_xml: &str) {
    let master = master_styles_block(styles_xml);
    let mut prefixes: Vec<String> = Vec::new();
    for occurrence in master.split('<').skip(1) {
        let head = occurrence
            .split([' ', '>', '/', '\t', '\n'])
            .next()
            .unwrap_or_default();
        if let Some((prefix, _)) = head.split_once(':')
            && !prefix.is_empty()
            && !prefixes.iter().any(|seen| seen == prefix)
        {
            prefixes.push(prefix.to_owned());
        }
    }
    for occurrence in master.split('=').take(master.split('=').count() - 1) {
        let tail = occurrence.rsplit([' ', '<']).next().unwrap_or_default();
        if let Some((prefix, _)) = tail.split_once(':')
            && !prefix.is_empty()
            && prefix != "xmlns"
            && !prefixes.iter().any(|seen| seen == prefix)
        {
            prefixes.push(prefix.to_owned());
        }
    }
    assert!(
        prefixes.len() > 1,
        "no prefixes found in the master-styles block; the scan is broken, not the writer: {master}"
    );
    for prefix in prefixes {
        assert!(
            styles_xml.contains(&format!("xmlns:{prefix}=")),
            "master-styles uses prefix {prefix:?} that styles.xml never declares: {styles_xml}"
        );
    }
}

fn assert_no_dangling_style_refs(region: &str, styles_xml: &str) {
    for attribute in ["text:style-name=\"", "table:style-name=\""] {
        for occurrence in region.split(attribute).skip(1) {
            let name = occurrence.split('"').next().expect("style name");
            assert!(
                styles_xml.contains(&format!("style:name=\"{name}\"")),
                "header/footer references automatic style {name:?} that styles.xml does not define: {styles_xml}"
            );
        }
    }
}

fn document_with_footer(
    build: impl FnOnce(&mut crate::docs::model::v1::Document, crate::docs::model::v1::HeaderFooterId),
) -> crate::docs::model::v1::Document {
    let styles = styles_with_master(
        r#"<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:footer><text:p>placeholder</text:p></style:footer></style:master-page></office:master-styles>"#,
    );
    let bytes = package_with_styles(styles);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    let mut document = imported.document;
    let footer_id = document.definitions().sections[0].footers[0].reference;
    build(&mut document, footer_id);
    document.validate().unwrap();
    document
}

fn test_ids() -> impl FnMut() -> crate::docs::model::NodeId {
    let mut next = 500_000_u128;
    move || {
        next += 1;
        crate::docs::model::NodeId::new(next).unwrap()
    }
}

#[test]
fn footer_page_number_field_and_logo_survive_the_export() {
    use crate::docs::model::v1::{
        Alignment as Align, Bookmark, BookmarkEnd, BookmarkId, Drawing, Extent, ExternalTarget,
        Field, FieldKind, Hyperlink, HyperlinkTarget as Target, MediaId, MediaReference, Paragraph,
        ParagraphProperties, Run, RunProperties, Table, TableCell, TableRow,
    };

    const LOGO_PART: &str = "Pictures/logo.png";
    const LOGO_BYTES: &[u8] = b"\x89PNG\r\n\x1a\nlogo-bytes";

    let mut fresh = test_ids();
    let media_id = MediaId::new(fresh());
    let bookmark_id = BookmarkId::new(fresh());
    let document = document_with_footer(|document, footer_id| {
        let definitions = document.definitions_mut();
        definitions.media.insert(
            media_id,
            MediaReference {
                relationship_id: LOGO_PART.to_owned(),
                media_type: "image/png".to_owned(),
                part_name: LOGO_PART.to_owned(),
            },
        );
        definitions.bookmarks.insert(
            bookmark_id,
            Bookmark {
                name: "FooterMark".to_owned(),
            },
        );
        let properties = ParagraphProperties {
            alignment: Some(Align::Center),
            ..Default::default()
        };
        let bold = RunProperties {
            bold: Some(true),
            ..Default::default()
        };
        let footer = definitions.footers.get_mut(&footer_id).expect("footer");
        footer.blocks = vec![
            BlockNode::Paragraph(Paragraph {
                id: fresh(),
                properties: properties.into(),
                inlines: vec![
                    InlineNode::BookmarkStart(crate::docs::model::v1::BookmarkStart {
                        id: fresh(),
                        bookmark: bookmark_id,
                    }),
                    InlineNode::Run(Run {
                        id: fresh(),
                        properties: bold.into(),
                        text: "Page ".to_owned(),
                    }),
                    InlineNode::Field(Box::new(Field {
                        id: fresh(),
                        instruction: "PAGE".to_owned(),
                        kind: FieldKind::Page,
                        inlines: Vec::new(),
                        form: None,
                        update: Default::default(),
                    })),
                    InlineNode::Run(Run {
                        id: fresh(),
                        properties: Default::default(),
                        text: " of ".to_owned(),
                    }),
                    InlineNode::Field(Box::new(Field {
                        id: fresh(),
                        instruction: "NUMPAGES".to_owned(),
                        kind: FieldKind::NumPages,
                        inlines: Vec::new(),
                        form: None,
                        update: Default::default(),
                    })),
                    InlineNode::Tab(crate::docs::model::v1::Tab { id: fresh() }),
                    InlineNode::Drawing(Box::new(Drawing {
                        id: fresh(),
                        media: media_id,
                        extent: Some(Extent {
                            width_emu: 914_400,
                            height_emu: 457_200,
                        }),
                        descr: Some("Company logo".to_owned()),
                        crop: None,
                        opacity: None,
                        hyperlink: None,
                        border: None,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    })),
                    InlineNode::Hyperlink(Box::new(Hyperlink {
                        id: fresh(),
                        target: Target::External(ExternalTarget {
                            url: "https://example.org/terms".to_owned(),
                            anchor: None,
                        }),
                        tooltip: None,
                        inlines: vec![InlineNode::Run(Run {
                            id: fresh(),
                            properties: Default::default(),
                            text: "Terms".to_owned(),
                        })],
                        history: false,
                    })),
                    InlineNode::BookmarkEnd(BookmarkEnd {
                        id: fresh(),
                        bookmark: bookmark_id,
                    }),
                ],
            }),
            BlockNode::Table(Box::new(Table {
                id: fresh(),
                grid: vec![crate::docs::model::v1::GridColumn {
                    width_twips: Some(2000),
                }],
                grid_change: None,
                properties: Default::default(),
                rows: vec![TableRow {
                    id: fresh(),
                    properties: Default::default(),
                    cells: vec![TableCell {
                        id: fresh(),
                        properties: Default::default(),
                        blocks: vec![BlockNode::Paragraph(Paragraph {
                            id: fresh(),
                            properties: Default::default(),
                            inlines: vec![InlineNode::Run(Run {
                                id: fresh(),
                                properties: Default::default(),
                                text: "celled".to_owned(),
                            })],
                        })],
                    }],
                }],
            })),
        ];
    });

    let mut retained = crate::docs::odf::OdfRetainedParts::default();
    retained.parts.insert(
        LOGO_PART.to_owned(),
        RetainedPart {
            media_type: "image/png".to_owned(),
            bytes: LOGO_BYTES.to_vec(),
        },
    );
    let export =
        write_odt_with_retained_parts(&document, &retained, OdfExportLimits::default()).unwrap();

    let mut package = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let styles_xml = String::from_utf8(package.read_part(STYLES_PART).unwrap()).unwrap();
    let master = master_styles_block(&styles_xml);
    let footer_region = master
        .split("<style:footer>")
        .nth(1)
        .and_then(|rest| rest.split("</style:footer>").next())
        .expect("footer region");

    for expected in [
        "<text:page-number/>",
        "<text:page-count/>",
        "<draw:image xlink:href=\"Pictures/logo.png\"/>",
        "<text:a xlink:type=\"simple\" xlink:href=\"https://example.org/terms\">",
        "<text:bookmark-start text:name=\"FooterMark\"/>",
        "<text:bookmark-end text:name=\"FooterMark\"/>",
        "<table:table",
        "celled",
        "<text:tab/>",
        "<svg:title>Company logo</svg:title>",
    ] {
        assert!(
            footer_region.contains(expected),
            "footer region missing {expected:?}: {footer_region}"
        );
    }
    assert!(
        footer_region.contains("<text:p text:style-name="),
        "footer paragraph carries no style: {footer_region}"
    );
    assert!(
        footer_region.contains("<text:span text:style-name="),
        "footer bold run carries no style: {footer_region}"
    );
    assert_no_dangling_style_refs(footer_region, &styles_xml);

    for declaration in [
        "xmlns:text=",
        "xmlns:table=",
        "xmlns:draw=",
        "xmlns:svg=",
        "xmlns:xlink=",
    ] {
        assert!(
            styles_xml.contains(declaration),
            "styles.xml root does not declare {declaration}: {styles_xml}"
        );
    }
    assert_every_master_prefix_is_declared(&styles_xml);

    assert_eq!(package.read_part(LOGO_PART).unwrap(), LOGO_BYTES);
    package.import_document(OdfImportLimits::default()).unwrap();

    let omitted: Vec<&str> = export
        .report
        .entries
        .iter()
        .filter(|entry| entry.feature.starts_with("odt.export.header_footer."))
        .map(|entry| entry.feature.as_str())
        .collect();
    assert!(
        omitted.is_empty(),
        "footer content still reported as header/footer loss: {omitted:?}"
    );
}

#[test]
fn a_numbered_list_in_a_footer_carries_its_list_style_into_styles_xml() {
    use crate::docs::model::v1::{
        AbstractNumbering, AbstractNumberingId, NumberFormat as Fmt, NumberingInstance,
        NumberingInstanceId, NumberingLevel, NumberingRef, Paragraph, ParagraphProperties, Run,
    };

    let mut fresh = test_ids();
    let abstract_id = AbstractNumberingId::new(fresh());
    let instance_id = NumberingInstanceId::new(fresh());
    let document = document_with_footer(|document, footer_id| {
        let definitions = document.definitions_mut();
        definitions.abstract_numbering.insert(
            abstract_id,
            AbstractNumbering {
                levels: vec![NumberingLevel {
                    level: 0,
                    start: 1,
                    num_fmt: Some(Fmt::Decimal),
                    lvl_text: Some("%1.".to_owned()),
                    lvl_jc: None,
                    suff: None,
                    is_lgl: false,
                    paragraph_properties: None,
                    run_properties: None,
                    style_ref: None,
                    lvl_restart: None,
                    pstyle: None,
                    template_code: None,
                    tentative: false,
                    picture_bullet: None,
                }],
                multi_level_type: None,
                num_style_link: None,
                style_link: None,
            },
        );
        definitions.numbering.insert(
            instance_id,
            NumberingInstance {
                abstract_ref: abstract_id,
                overrides: Vec::new(),
            },
        );
        let numbered = ParagraphProperties {
            numbering: Some(NumberingRef {
                instance: instance_id,
                level: 0,
            }),
            ..Default::default()
        };
        let footer = definitions.footers.get_mut(&footer_id).expect("footer");
        footer.blocks = vec![BlockNode::Paragraph(Paragraph {
            id: fresh(),
            properties: numbered.clone().into(),
            inlines: vec![InlineNode::Run(Run {
                id: fresh(),
                properties: Default::default(),
                text: "item".to_owned(),
            })],
        })];
        document.body_mut().push(BlockNode::Paragraph(Paragraph {
            id: fresh(),
            properties: numbered.into(),
            inlines: vec![InlineNode::Run(Run {
                id: fresh(),
                properties: Default::default(),
                text: "body item".to_owned(),
            })],
        }));
    });

    let export = write_odt(&document, OdfExportLimits::default()).unwrap();
    let mut package = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let styles_xml = String::from_utf8(package.read_part(STYLES_PART).unwrap()).unwrap();
    let footer_region = master_styles_block(&styles_xml)
        .split("<style:footer>")
        .nth(1)
        .and_then(|rest| rest.split("</style:footer>").next())
        .expect("footer region");

    assert!(
        footer_region.contains("<text:list"),
        "footer list was not emitted: {footer_region}"
    );
    assert!(
        footer_region.contains("item"),
        "footer list text was not emitted: {footer_region}"
    );
    assert_no_dangling_style_refs(footer_region, &styles_xml);
    assert!(
        styles_xml.contains("<text:list-style"),
        "styles.xml defines no list style for the footer list: {styles_xml}"
    );
    assert!(
        !footer_region.contains("text:continue-numbering"),
        "footer list claims to continue a body list: {footer_region}"
    );
    assert_every_master_prefix_is_declared(&styles_xml);
    package.import_document(OdfImportLimits::default()).unwrap();
}

#[test]
fn header_text_that_looks_like_a_namespace_prefix_stays_deterministic() {
    use crate::docs::model::v1::{Paragraph, Run};

    let mut fresh = test_ids();
    let document = document_with_footer(|document, footer_id| {
        let definitions = document.definitions_mut();
        let footer = definitions.footers.get_mut(&footer_id).expect("footer");
        footer.blocks = vec![BlockNode::Paragraph(Paragraph {
            id: fresh(),
            properties: Default::default(),
            inlines: vec![InlineNode::Run(Run {
                id: fresh(),
                properties: Default::default(),
                text: "see table: 3 and <draw:frame> & co".to_owned(),
            })],
        })];
    });

    let first = write_odt(&document, OdfExportLimits::default()).unwrap();
    let second = write_odt(&document, OdfExportLimits::default()).unwrap();
    assert_eq!(first.bytes, second.bytes, "export must stay deterministic");

    let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
    let styles_xml = String::from_utf8(package.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(
        styles_xml.contains("see<text:s/>table:<text:s/>3<text:s/>and<text:s/>&lt;draw:frame&gt;"),
        "header text was not escaped: {styles_xml}"
    );
    assert!(
        !styles_xml.contains("<draw:frame"),
        "header text became markup: {styles_xml}"
    );
    assert_every_master_prefix_is_declared(&styles_xml);
    let reopened = package.import_document(OdfImportLimits::default()).unwrap();
    reopened.document.validate().unwrap();
    let reference = reopened.document.definitions().sections[0].footers[0].reference;
    let footer = reopened
        .document
        .definitions()
        .footers
        .get(&reference)
        .expect("footer");
    let BlockNode::Paragraph(paragraph) = &footer.blocks[0] else {
        panic!("footer paragraph")
    };
    let InlineNode::Run(run) = &paragraph.inlines[0] else {
        panic!("footer run")
    };
    assert_eq!(run.text, "see table: 3 and <draw:frame> & co");
}

#[test]
fn header_content_a_page_region_cannot_host_is_reported_not_written() {
    use crate::docs::model::v1::{
        Field, FieldKind, FormFieldData, FormFieldKind, FormTextInput, Note, NoteId, NoteKind,
        NoteReference, Paragraph, Revision, RevisionKind, Run,
    };

    let mut fresh = test_ids();
    let note_id = NoteId::new(fresh());
    let document = document_with_footer(|document, footer_id| {
        let definitions = document.definitions_mut();
        definitions.footnotes.insert(
            note_id,
            Note {
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: fresh(),
                    properties: Default::default(),
                    inlines: vec![InlineNode::Run(Run {
                        id: fresh(),
                        properties: Default::default(),
                        text: "note body".to_owned(),
                    })],
                })],
            },
        );
        let footer = definitions.footers.get_mut(&footer_id).expect("footer");
        footer.blocks = vec![BlockNode::Paragraph(Paragraph {
            id: fresh(),
            properties: Default::default(),
            inlines: vec![
                InlineNode::Field(Box::new(Field {
                    id: fresh(),
                    instruction: "FORMTEXT".to_owned(),
                    kind: FieldKind::Other {
                        keyword: "FORMTEXT".to_owned(),
                    },
                    inlines: vec![InlineNode::Run(Run {
                        id: fresh(),
                        properties: Default::default(),
                        text: "typed".to_owned(),
                    })],
                    form: Some(FormFieldData {
                        name: None,
                        enabled: None,
                        calc_on_exit: None,
                        help_text: None,
                        status_text: None,
                        entry_macro: None,
                        exit_macro: None,
                        kind: FormFieldKind::TextInput(FormTextInput {
                            text_type: None,
                            default: None,
                            max_length: None,
                            format: None,
                        }),
                    }),
                    update: Default::default(),
                })),
                InlineNode::Revision(Box::new(Revision {
                    id: fresh(),
                    kind: RevisionKind::Insertion,
                    author: Some("Ada".to_owned()),
                    date: None,
                    revision_id: None,
                    editor_group: None,
                    inlines: vec![InlineNode::Run(Run {
                        id: fresh(),
                        properties: Default::default(),
                        text: "added".to_owned(),
                    })],
                })),
                InlineNode::Revision(Box::new(Revision {
                    id: fresh(),
                    kind: RevisionKind::Deletion,
                    author: Some("Ada".to_owned()),
                    date: None,
                    revision_id: None,
                    editor_group: None,
                    inlines: vec![InlineNode::Run(Run {
                        id: fresh(),
                        properties: Default::default(),
                        text: "REMOVED".to_owned(),
                    })],
                })),
                InlineNode::NoteReference(NoteReference {
                    id: fresh(),
                    kind: NoteKind::Footnote,
                    note: note_id,
                }),
            ],
        })];
    });

    let export = write_odt(&document, OdfExportLimits::default()).unwrap();
    let mut package = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let styles_xml = String::from_utf8(package.read_part(STYLES_PART).unwrap()).unwrap();
    let footer_region = master_styles_block(&styles_xml)
        .split("<style:footer>")
        .nth(1)
        .and_then(|rest| rest.split("</style:footer>").next())
        .expect("footer region");

    assert!(footer_region.contains("typed"), "{footer_region}");
    assert!(footer_region.contains("added"), "{footer_region}");
    for forbidden in ["draw:control", "text:change", "text:note", "REMOVED"] {
        assert!(
            !footer_region.contains(forbidden),
            "footer region emitted unresolvable/deleted {forbidden:?}: {footer_region}"
        );
    }
    let reported: Vec<&str> = export
        .report
        .entries
        .iter()
        .map(|entry| entry.feature.as_str())
        .collect();
    for feature in [
        "odt.export.header_footer.form_field",
        "odt.export.header_footer.tracked_insertion",
        "odt.export.header_footer.tracked_deletion",
        "odt.export.header_footer.note",
    ] {
        assert!(
            reported.contains(&feature),
            "{feature} not reported: {reported:?}"
        );
    }
    package.import_document(OdfImportLimits::default()).unwrap();
}

#[test]
fn geometry_only_styles_have_no_master_page() {
    let bytes = package_with_styles(styles_with_master(""));
    let document = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap()
        .document;
    let export =
        crate::docs::odf::write_odt(&document, crate::docs::odf::OdfExportLimits::default())
            .unwrap();
    let mut package = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let styles_out = String::from_utf8(package.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(!styles_out.contains("master-page"));
    assert!(!styles_out.contains("xmlns:text"));
}

#[test]
fn header_trailing_text_is_charged_against_inline_budget() {
    let styles = styles_with_master(
        r#"<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>a<text:tab/>b</text:p></style:header></style:master-page></office:master-styles>"#,
    );
    let bytes = package_with_styles(styles);
    let error = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits {
            max_inline_nodes: 2,
            ..OdfImportLimits::default()
        })
        .unwrap_err();
    assert!(matches!(
        error,
        OdfError::LimitExceeded {
            limit: "odf_content_inline_nodes",
            ..
        }
    ));
}

#[test]
fn out_of_domain_page_geometry_is_clamped_and_reported() {
    let styles = br#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.4"><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="50in" fo:page-height="60in" fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm" style:print-orientation="portrait"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>H</text:p></style:header></style:master-page></office:master-styles></office:document-styles>"#.to_vec();
    let imported = OdtPackage::open(&package_with_styles(styles), OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    imported.document.validate().unwrap();
    let section = &imported.document.definitions().sections[0];
    assert_eq!(section.page_size.width_twips, 31_680);
    assert_eq!(section.page_size.height_twips, 31_680);
    assert_eq!(section.headers.len(), 1);
    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.page-layout.out-of-range")
    );
}

#[test]
fn empty_header_region_is_dropped_on_import_and_export() {
    let styles = styles_with_master(
        r#"<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header></style:header><style:footer><text:p>F</text:p></style:footer></style:master-page></office:master-styles>"#,
    );
    let document = OdtPackage::open(&package_with_styles(styles), OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap()
        .document;
    let section = &document.definitions().sections[0];
    assert!(
        section.headers.is_empty(),
        "empty header must not become a def"
    );
    assert_eq!(section.footers.len(), 1);

    let export =
        crate::docs::odf::write_odt(&document, crate::docs::odf::OdfExportLimits::default())
            .unwrap();
    let mut package = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let styles_out = String::from_utf8(package.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(!styles_out.contains("<style:header>"));
    assert!(styles_out.contains("<style:footer><text:p>F</text:p></style:footer>"));
}

#[test]
fn document_default_styles_map_to_document_defaults() {
    let styles = br#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:styles><style:default-style style:family="paragraph"><style:paragraph-properties fo:text-align="center"/></style:default-style><style:default-style style:family="text"><style:text-properties fo:font-weight="bold"/></style:default-style></office:styles></office:document-styles>"#.to_vec();
    let imported = OdtPackage::open(&package_with_styles(styles), OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    imported.document.validate().unwrap();
    let defaults = imported
        .document
        .definitions()
        .document_defaults
        .as_ref()
        .expect("document defaults");
    assert_eq!(
        defaults.paragraph.as_ref().unwrap().alignment,
        Some(Alignment::Center)
    );
    assert_eq!(defaults.run.as_ref().unwrap().bold, Some(true));

    let document = imported.document;
    let first =
        crate::docs::odf::write_odt(&document, crate::docs::odf::OdfExportLimits::default())
            .unwrap();
    let second =
        crate::docs::odf::write_odt(&document, crate::docs::odf::OdfExportLimits::default())
            .unwrap();
    assert_eq!(first.bytes, second.bytes);
    let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
    let styles_out = String::from_utf8(package.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(styles_out.contains(
        "<office:styles><style:default-style style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"center\"/></style:default-style>"
    ));
    assert!(styles_out.contains(
        "<style:default-style style:family=\"text\"><style:text-properties fo:font-weight=\"bold\"/></style:default-style></office:styles>"
    ));
    let reopened = package.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, document);
    let reexported = crate::docs::odf::write_odt(
        &reopened.document,
        crate::docs::odf::OdfExportLimits::default(),
    )
    .unwrap();
    assert_eq!(reexported.bytes, first.bytes);
}

#[test]
fn paragraph_default_text_properties_become_run_defaults() {
    let styles = br#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:styles><style:default-style style:family="paragraph"><style:text-properties fo:font-weight="bold" fo:font-size="12pt"/></style:default-style></office:styles></office:document-styles>"#.to_vec();
    let imported = OdtPackage::open(&package_with_styles(styles), OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    imported.document.validate().unwrap();
    let run = imported
        .document
        .definitions()
        .document_defaults
        .as_ref()
        .and_then(|defaults| defaults.run.as_ref())
        .expect("run defaults from paragraph default");
    assert_eq!(run.bold, Some(true));
    assert_eq!(run.size_half_points, Some(24));
}

#[test]
fn duplicate_default_style_is_reported_first_wins() {
    let styles = br#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:styles><style:default-style style:family="text"><style:text-properties fo:font-weight="bold"/></style:default-style><style:default-style style:family="text"><style:text-properties fo:font-weight="normal"/></style:default-style></office:styles></office:document-styles>"#.to_vec();
    let imported = OdtPackage::open(&package_with_styles(styles), OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    assert_eq!(
        imported
            .document
            .definitions()
            .document_defaults
            .as_ref()
            .unwrap()
            .run
            .as_ref()
            .unwrap()
            .bold,
        Some(true)
    );
    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.style.default-style.shadowed")
    );
}

#[test]
fn default_style_in_automatic_styles_is_rejected() {
    let styles = br#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:default-style style:family="text"><style:text-properties fo:font-weight="bold"/></style:default-style></office:automatic-styles></office:document-styles>"#.to_vec();
    let imported = OdtPackage::open(&package_with_styles(styles), OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    assert!(imported.document.definitions().document_defaults.is_none());
    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.style.default-style.placement")
    );
}

fn image_content(href: &str) -> Vec<u8> {
    format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.4"><office:body><office:text><text:p><draw:frame><draw:image xlink:href="{href}"/></draw:frame></text:p></office:text></office:body></office:document-content>"#
    )
    .into_bytes()
}

fn image_package(content: Vec<u8>, image_entries: &str, extra: &[Entry]) -> Vec<u8> {
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/>{image_entries}</m:manifest>"#
    )
    .into_bytes();
    let mut entries = vec![
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ];
    entries.extend_from_slice(extra);
    package(&entries)
}

#[test]
fn part_path_normalization_folds_escape_case() {
    use crate::docs::odf::package::normalized_part_path;
    assert_eq!(
        normalized_part_path("Pictures/a%2bb.png"),
        normalized_part_path("Pictures/a%2Bb.png")
    );
    assert_eq!(normalized_part_path("Pictures/50%.png"), "Pictures/50%.png");
    assert_eq!(normalized_part_path("Pictures/x.png"), "Pictures/x.png");
}

#[test]
fn manifest_media_type_is_authoritative_for_images() {
    let bytes = image_package(
        image_content("Pictures/pic.dat"),
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    imported.document.validate().unwrap();
    let (_, media) = imported.document.definitions().media.iter().next().unwrap();
    assert_eq!(media.part_name, "Pictures/pic.dat");
    assert_eq!(media.media_type, "image/png");
    assert!(
        !imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.draw.image-missing-part")
    );
}

#[test]
fn preserving_writer_emits_draw_frame_and_repackages_bytes() {
    let bytes = image_package(
        image_content("Pictures/pic.dat"),
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let document = imported.document;

    let preserved =
        write_odt_with_retained_parts(&document, &retained, OdfExportLimits::default()).unwrap();
    let mut out = OdtPackage::open(&preserved.bytes, OdfPackageLimits::default()).unwrap();
    let content = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content.contains("<draw:frame"));
    assert!(content.contains("xlink:href=\"Pictures/pic.dat\""));
    assert_eq!(out.read_part("Pictures/pic.dat").unwrap(), b"\x89PNG\r\n");

    let semantic = write_odt(&document, OdfExportLimits::default()).unwrap();
    let mut plain = OdtPackage::open(&semantic.bytes, OdfPackageLimits::default()).unwrap();
    let plain_content = String::from_utf8(plain.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(!plain_content.contains("draw:frame"));
    assert!(plain.read_part("Pictures/pic.dat").is_err());
}

#[test]
fn floating_anchored_image_round_trips() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.4"><office:body><office:text><text:p><draw:frame text:anchor-type="page" draw:z-index="2" svg:x="5cm" svg:y="3cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();

    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    assert_eq!(anchored.extent.width_emu, 4 * 360_000);
    assert_eq!(anchored.extent.height_emu, 2 * 360_000);
    assert_eq!(
        anchored.anchor.horizontal.relative_from,
        HorizontalAnchor::Page
    );
    assert_eq!(anchored.anchor.vertical.relative_from, VerticalAnchor::Page);
    assert_eq!(
        anchored.anchor.horizontal.position,
        HorizontalPosition::Offset(5 * 360_000)
    );
    assert_eq!(
        anchored.anchor.vertical.position,
        VerticalPosition::Offset(3 * 360_000)
    );
    assert_eq!(anchored.anchor.wrap, WrapMode::Square);
    assert!(!anchored.anchor.behind_doc);
    assert_eq!(anchored.relative_height, Some(2));

    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(
        r#"<draw:frame text:anchor-type="page" draw:z-index="2" svg:x="5.0000cm" svg:y="3.0000cm" svg:width="4.0000cm" svg:height="2.0000cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame>"#
    ));
    assert!(!content_out.contains("style:wrap"));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let retained2 = out
        .retained_media_parts(&reopened.document, OdfImportLimits::default())
        .unwrap();
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained2, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

fn floating_image_package(content: Vec<u8>) -> Vec<u8> {
    image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    )
}

#[test]
fn floating_image_mirror_round_trips() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="fr1" style:family="graphic"><style:graphic-properties draw:mirror="horizontal vertical"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:frame draw:style-name="fr1" text:anchor-type="page" svg:x="5cm" svg:y="3cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = floating_image_package(content);
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    assert!(anchored.flip_h);
    assert!(anchored.flip_v);
    assert!(anchored.crop.is_none());
    assert!(anchored.border.is_none());
    assert_eq!(anchored.rotation, None);

    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"draw:mirror="horizontal vertical""#));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let retained2 = out
        .retained_media_parts(&reopened.document, OdfImportLimits::default())
        .unwrap();
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained2, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn floating_image_border_round_trips() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="fr1" style:family="graphic"><style:graphic-properties fo:border="0.06cm solid #ff0000"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:frame draw:style-name="fr1" text:anchor-type="page" svg:x="5cm" svg:y="3cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = floating_image_package(content);
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    assert_eq!(
        anchored.border,
        Some(ShapeStroke {
            color: Rgba {
                r: 255,
                g: 0,
                b: 0,
                a: 255,
            },
            width_emu: 6 * 3600,
            dash: None,
            head_end: None,
            tail_end: None,
        })
    );
    assert!(!anchored.flip_h);
    assert!(!anchored.flip_v);

    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"fo:border="0.0600cm solid #ff0000""#));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let retained2 = out
        .retained_media_parts(&reopened.document, OdfImportLimits::default())
        .unwrap();
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained2, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn floating_image_non_grid_border_width_is_idempotent() {
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="fr1" style:family="graphic"><style:graphic-properties fo:border="1pt solid #ff0000"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:frame draw:style-name="fr1" text:anchor-type="page" svg:x="5cm" svg:y="3cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let bytes = floating_image_package(content);
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();

    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"fo:border="0.0352cm solid #ff0000""#));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    let retained2 = out
        .retained_media_parts(&reopened.document, OdfImportLimits::default())
        .unwrap();
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained2, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn floating_image_mirror_on_even_is_deferred() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="fr1" style:family="graphic"><style:graphic-properties draw:mirror="horizontal-on-even"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:frame draw:style-name="fr1" text:anchor-type="page" svg:x="5cm" svg:y="3cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = floating_image_package(content);
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    assert!(!anchored.flip_h);
    assert!(!anchored.flip_v);
    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.style.graphic-mirror-deferred")
    );
    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(!content_out.contains("draw:mirror"));
}

#[test]
fn floating_image_clip_and_transform_are_deferred() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="fr1" style:family="graphic"><style:graphic-properties fo:clip="rect(0.5cm 0.5cm 0.5cm 0.5cm)"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:frame draw:style-name="fr1" text:anchor-type="page" draw:transform="rotate(0.5) translate(5cm 3cm)" svg:x="5cm" svg:y="3cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = floating_image_package(content);
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    assert!(anchored.crop.is_none());
    assert_eq!(anchored.rotation, None);
    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.style.graphic-clip-deferred")
    );
    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.draw.frame-transform-deferred")
    );
    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(!content_out.contains("fo:clip"));
    assert!(!content_out.contains("draw:transform"));
}

#[test]
fn floating_anchor_horizontal_rel_round_trips() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:horizontal-rel="page-content"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:frame draw:style-name="fr1" text:anchor-type="page" svg:x="5cm" svg:y="3cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    assert_eq!(
        anchored.anchor.horizontal.relative_from,
        HorizontalAnchor::Margin
    );
    assert_eq!(anchored.anchor.vertical.relative_from, VerticalAnchor::Page);

    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"style:horizontal-rel="page-content""#));
    assert!(!content_out.contains("style:vertical-rel"));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let retained2 = out
        .retained_media_parts(&reopened.document, OdfImportLimits::default())
        .unwrap();
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained2, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn floating_anchor_wrap_and_distances_round_trip() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:wrap="run-through" style:run-through="background" fo:margin-top="0.2cm" fo:margin-bottom="0.2cm" fo:margin-left="0.3cm" fo:margin-right="0.3cm"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:frame draw:style-name="fr1" text:anchor-type="page" svg:x="5cm" svg:y="3cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    assert_eq!(anchored.anchor.wrap, WrapMode::None);
    assert!(anchored.anchor.behind_doc);
    assert_eq!(anchored.anchor.wrap_distances.top_emu, 72_000);
    assert_eq!(anchored.anchor.wrap_distances.bottom_emu, 72_000);
    assert_eq!(anchored.anchor.wrap_distances.start_emu, 108_000);
    assert_eq!(anchored.anchor.wrap_distances.end_emu, 108_000);

    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(
        r#"<style:graphic-properties style:wrap="run-through" style:run-through="background" fo:margin-top="0.2000cm" fo:margin-bottom="0.2000cm" fo:margin-left="0.3000cm" fo:margin-right="0.3000cm"/>"#
    ));
    assert!(content_out.contains(r#"style:family="graphic""#));
    assert!(content_out.contains("draw:style-name="));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let retained2 = out
        .retained_media_parts(&reopened.document, OdfImportLimits::default())
        .unwrap();
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained2, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn floating_anchor_graphic_style_inheritance_and_bad_margin_report() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="grParent" style:family="graphic"><style:graphic-properties style:wrap="none"/></style:style><style:style style:name="fr1" style:family="graphic" style:parent-style-name="grParent"><style:graphic-properties style:wrap="run-through" style:run-through="background" fo:margin-top="-0.5cm"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:frame draw:style-name="fr1" text:anchor-type="page" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    assert_eq!(anchored.anchor.wrap, WrapMode::None);
    assert!(anchored.anchor.behind_doc);
    assert_eq!(anchored.anchor.wrap_distances.top_emu, 0);
    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.style.graphic-margin-dropped")
    );
}

#[test]
fn floating_anchor_negative_offset_is_clamped_with_a_finding() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.4"><office:body><office:text><text:p><draw:frame text:anchor-type="page" svg:x="-2cm" svg:y="3cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.draw.anchor-offset-clamped")
    );
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    assert_eq!(
        anchored.anchor.horizontal.position,
        HorizontalPosition::Offset(0)
    );
    assert_eq!(
        anchored.anchor.vertical.position,
        VerticalPosition::Offset(3 * 360_000)
    );
}

#[test]
fn preserving_export_folds_multiline_alt_text() {
    let content = "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" office:version=\"1.4\"><office:body><office:text><text:p><draw:frame><draw:image xlink:href=\"Pictures/pic.dat\"/><svg:title>line one\nline two</svg:title></draw:frame></text:p></office:text></office:body></office:document-content>".as_bytes().to_vec();
    let bytes = image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let preserved =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&preserved.bytes, OdfPackageLimits::default()).unwrap();
    let out_content = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(out_content.contains("<svg:title>line one line two</svg:title>"));
}

#[test]
fn only_referenced_retained_parts_are_repackaged() {
    let bytes = image_package(
        image_content("Pictures/pic.dat"),
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let mut retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    retained.parts.insert(
        "Pictures/orphan.png".to_owned(),
        RetainedPart {
            media_type: "image/png".to_owned(),
            bytes: vec![1, 2, 3],
        },
    );
    let preserved =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&preserved.bytes, OdfPackageLimits::default()).unwrap();
    assert!(out.read_part("Pictures/pic.dat").is_ok());
    assert!(out.read_part("Pictures/orphan.png").is_err());
}

#[test]
fn unknown_parts_are_retained_repackaged_and_fixed_point() {
    let bytes = image_package(
        CONTENT.to_vec(),
        r#"<m:file-entry m:full-path="Thumbnails/thumbnail.png" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Thumbnails/thumbnail.png",
            bytes: b"THUMB".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    assert!(retained.parts.is_empty());
    assert!(retained.unknown.contains_key("Thumbnails/thumbnail.png"));

    let preserved =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&preserved.bytes, OdfPackageLimits::default()).unwrap();
    assert_eq!(out.read_part("Thumbnails/thumbnail.png").unwrap(), b"THUMB");
    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    let retained2 = out
        .retained_media_parts(&reopened.document, OdfImportLimits::default())
        .unwrap();
    let reexported =
        write_odt_with_retained_parts(&reopened.document, &retained2, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexported.bytes, preserved.bytes);
}

#[test]
fn hand_built_retained_parts_are_sanitized_on_export() {
    let bytes = image_package(
        image_content("Pictures/pic.dat"),
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let mut retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    retained.unknown.insert(
        "Pictures/pic.dat".to_owned(),
        RetainedPart {
            media_type: "image/png".to_owned(),
            bytes: vec![9],
        },
    );
    retained.unknown.insert(
        "../evil.png".to_owned(),
        RetainedPart {
            media_type: "image/png".to_owned(),
            bytes: vec![9],
        },
    );
    let preserved =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&preserved.bytes, OdfPackageLimits::default()).unwrap();
    assert_eq!(out.read_part("Pictures/pic.dat").unwrap(), b"\x89PNG\r\n");
    assert!(out.read_part("../evil.png").is_err());
}

#[test]
fn reserved_name_image_is_not_retained_or_repackaged() {
    let bytes = image_package(image_content("content.xml"), "", &[]);
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    assert!(retained.is_empty());
    let preserved =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    OdtPackage::open(&preserved.bytes, OdfPackageLimits::default()).unwrap();
}

#[test]
fn missing_image_part_is_reported() {
    let bytes = image_package(image_content("Pictures/missing.png"), "", &[]);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    imported.document.validate().unwrap();
    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.draw.image-missing-part")
    );
}

fn fixture_odt() -> Vec<u8> {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.4"><office:body><office:text><text:p>Body</text:p><text:p><draw:frame svg:width="2cm" svg:height="2cm"><draw:image xlink:href="Pictures/img.png"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let styles = br#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.4"><office:styles><style:default-style style:family="paragraph"><style:text-properties fo:font-weight="bold"/></style:default-style></office:styles><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm" style:print-orientation="portrait"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Head</text:p></style:header><style:footer><text:p>Foot</text:p></style:footer></style:master-page></office:master-styles></office:document-styles>"#.to_vec();
    let meta = br#"<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" office:version="1.4"><office:meta><dc:title>Fixture</dc:title></office:meta></office:document-meta>"#.to_vec();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/><m:file-entry m:full-path="styles.xml" m:media-type="text/xml"/><m:file-entry m:full-path="meta.xml" m:media-type="text/xml"/><m:file-entry m:full-path="Pictures/img.png" m:media-type="image/png"/><m:file-entry m:full-path="Thumbnails/thumbnail.png" m:media-type="image/png"/><m:file-entry m:full-path="settings.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let text = |name: &'static str, bytes: Vec<u8>| Entry {
        name,
        bytes,
        compression: CompressionMethod::Deflated,
        local_extra: false,
    };
    package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        text(MANIFEST_PART, manifest),
        text(CONTENT_PART, content),
        text(STYLES_PART, styles),
        text("meta.xml", meta),
        text("Pictures/img.png", b"\x89PNG\r\nIMG".to_vec()),
        text("Thumbnails/thumbnail.png", b"THUMB".to_vec()),
        text("settings.xml", b"<x/>".to_vec()),
    ])
}

#[test]
fn realistic_multipart_odt_round_trips_and_preserves() {
    let bytes = fixture_odt();
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    imported.document.validate().unwrap();

    let definitions = imported.document.definitions();
    assert_eq!(definitions.sections[0].page_size.width_twips, 11_906);
    assert_eq!(definitions.sections[0].headers.len(), 1);
    assert_eq!(definitions.sections[0].footers.len(), 1);
    assert_eq!(
        definitions
            .document_defaults
            .as_ref()
            .and_then(|d| d.run.as_ref())
            .and_then(|r| r.bold),
        Some(true)
    );
    assert_eq!(definitions.media.len(), 1);
    assert_eq!(
        imported
            .document
            .properties()
            .and_then(|p| p.core.title.as_deref()),
        Some("Fixture")
    );

    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    assert!(retained.parts.contains_key("Pictures/img.png"));
    assert!(retained.unknown.contains_key("Thumbnails/thumbnail.png"));
    assert!(retained.unknown.contains_key("settings.xml"));

    let preserved =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&preserved.bytes, OdfPackageLimits::default()).unwrap();
    assert_eq!(
        out.read_part("Pictures/img.png").unwrap(),
        b"\x89PNG\r\nIMG"
    );
    assert_eq!(out.read_part("Thumbnails/thumbnail.png").unwrap(), b"THUMB");
    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    reopened.document.validate().unwrap();
    assert_eq!(reopened.document.definitions().media.len(), 1);
    assert_eq!(reopened.document.definitions().sections[0].headers.len(), 1);

    let retained2 = out
        .retained_media_parts(&reopened.document, OdfImportLimits::default())
        .unwrap();
    let reexported =
        write_odt_with_retained_parts(&reopened.document, &retained2, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexported.bytes, preserved.bytes);
}

#[test]
fn mimetype_must_be_first_stored_exact_and_without_extra_data() {
    let mut not_first = minimal_entries("1.4");
    not_first.swap(0, 1);
    assert_eq!(
        OdtPackage::open(&package(&not_first), OdfPackageLimits::default()).unwrap_err(),
        OdfError::MimetypeNotFirst
    );

    let mut compressed = minimal_entries("1.4");
    compressed[0].compression = CompressionMethod::Deflated;
    assert_eq!(
        OdtPackage::open(&package(&compressed), OdfPackageLimits::default()).unwrap_err(),
        OdfError::MimetypeCompressed
    );

    let mut extra = minimal_entries("1.4");
    extra[0].local_extra = true;
    assert_eq!(
        OdtPackage::open(&package(&extra), OdfPackageLimits::default()).unwrap_err(),
        OdfError::MimetypeExtraField
    );

    let mut wrong = minimal_entries("1.4");
    wrong[0].bytes = b"application/vnd.oasis.opendocument.spreadsheet".to_vec();
    assert_eq!(
        OdtPackage::open(&package(&wrong), OdfPackageLimits::default()).unwrap_err(),
        OdfError::InvalidMimetype
    );
}

#[test]
fn manifest_root_coverage_duplicates_and_versions_fail_closed() {
    let mut wrong_root = minimal_entries("1.4");
    wrong_root[1].bytes = manifest("1.4", "application/octet-stream", "");
    assert_eq!(
        OdtPackage::open(&package(&wrong_root), OdfPackageLimits::default()).unwrap_err(),
        OdfError::ManifestMismatch
    );

    let mut missing_content = minimal_entries("1.4");
    missing_content[1].bytes = format!(
        r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.4"><manifest:file-entry manifest:full-path="/" manifest:media-type="{ODT_MIME}"/></manifest:manifest>"#
    )
    .into_bytes();
    assert_eq!(
        OdtPackage::open(&package(&missing_content), OdfPackageLimits::default()).unwrap_err(),
        OdfError::ManifestMismatch
    );

    let mut duplicate = minimal_entries("1.4");
    duplicate[1].bytes = manifest(
        "1.4",
        ODT_MIME,
        r#"</m:file-entry><m:file-entry m:full-path="content.xml" m:media-type="text/xml">"#,
    );
    assert_eq!(
        OdtPackage::open(&package(&duplicate), OdfPackageLimits::default()).unwrap_err(),
        OdfError::ManifestMismatch
    );

    let unsupported = package(&minimal_entries("1.5"));
    assert_eq!(
        OdtPackage::open(&unsupported, OdfPackageLimits::default()).unwrap_err(),
        OdfError::UnsupportedVersion
    );

    let mut unsafe_directory = minimal_entries("1.4");
    unsafe_directory[1].bytes = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/><m:file-entry m:full-path="../" m:media-type=""/></m:manifest>"#
    )
    .into_bytes();
    assert_eq!(
        OdtPackage::open(&package(&unsafe_directory), OdfPackageLimits::default()).unwrap_err(),
        OdfError::ManifestMismatch
    );

    let mut encoded_traversal = minimal_entries("1.4");
    encoded_traversal[1].bytes = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/><m:file-entry m:full-path="%2e%2e/" m:media-type=""/></m:manifest>"#
    )
    .into_bytes();
    assert_eq!(
        OdtPackage::open(&package(&encoded_traversal), OdfPackageLimits::default()).unwrap_err(),
        OdfError::ManifestMismatch
    );
}

#[test]
fn encryption_dtd_and_active_content_are_refused() {
    let mut encrypted = minimal_entries("1.4");
    encrypted[1].bytes = manifest("1.4", ODT_MIME, "<m:encryption-data/>");
    assert_eq!(
        OdtPackage::open(&package(&encrypted), OdfPackageLimits::default()).unwrap_err(),
        OdfError::EncryptedDocument
    );

    let mut dtd = minimal_entries("1.4");
    dtd[1].bytes = format!(
        r#"<!DOCTYPE manifest [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.4"><manifest:file-entry manifest:full-path="/" manifest:media-type="{ODT_MIME}"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#
    )
    .into_bytes();
    assert_eq!(
        OdtPackage::open(&package(&dtd), OdfPackageLimits::default()).unwrap_err(),
        OdfError::MalformedManifest
    );

    let mut active = minimal_entries("1.4");
    active.push(Entry {
        name: "Basic/Standard/Module1.xml",
        bytes: b"macro".to_vec(),
        compression: CompressionMethod::Stored,
        local_extra: false,
    });
    active[1].bytes = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/><m:file-entry m:full-path="Basic/Standard/Module1.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    assert_eq!(
        OdtPackage::open(&package(&active), OdfPackageLimits::default()).unwrap_err(),
        OdfError::ActiveContent
    );
}

#[test]
fn signatures_are_presence_facts_not_validity_claims() {
    let mut entries = minimal_entries("1.4");
    entries.push(Entry {
        name: "META-INF/documentsignatures.xml",
        bytes: b"<signatures/>".to_vec(),
        compression: CompressionMethod::Deflated,
        local_extra: false,
    });
    let bytes = package(&entries);
    let odt = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    assert!(odt.has_signatures());
}

#[test]
fn limits_and_cancellation_are_enforced_atomically() {
    let bytes = package(&minimal_entries("1.4"));
    let cancellation = CancellationToken::default();
    cancellation.cancel();
    assert_eq!(
        OdtPackage::open_with_cancellation(&bytes, OdfPackageLimits::default(), &cancellation,)
            .unwrap_err(),
        OdfError::Cancelled
    );

    let limits = OdfPackageLimits {
        max_manifest_bytes: 8,
        ..OdfPackageLimits::default()
    };
    assert!(matches!(
        OdtPackage::open(&bytes, limits),
        Err(OdfError::LimitExceeded {
            limit: "odf_manifest_bytes",
            ..
        })
    ));

    let invalid = OdfPackageLimits {
        max_xml_depth: usize::MAX,
        ..OdfPackageLimits::default()
    };
    assert!(matches!(
        OdtPackage::open(&bytes, invalid),
        Err(OdfError::InvalidLimitConfiguration {
            limit: "odf_xml_depth",
            ..
        })
    ));
}

#[test]
fn standalone_rectangle_shape_round_trips() {
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#3366cc" draw:stroke="solid" svg:stroke-width="0.05cm" svg:stroke-color="#112233"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:rect draw:style-name="gr1" text:anchor-type="paragraph" svg:x="2cm" svg:y="1cm" svg:width="5cm" svg:height="3cm"/></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let bytes = package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ]);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();

    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &paragraph.inlines[0] else {
        panic!("group")
    };
    assert_eq!(group.extent.width_emu, 5 * 360_000);
    assert_eq!(group.extent.height_emu, 3 * 360_000);
    assert_eq!(
        group.anchor.as_ref().unwrap().horizontal.relative_from,
        HorizontalAnchor::Column
    );
    assert_eq!(
        group.anchor.as_ref().unwrap().horizontal.position,
        HorizontalPosition::Offset(2 * 360_000)
    );
    let [GroupChild::Shape(shape)] = group.children.as_slice() else {
        panic!("one shape child")
    };
    assert_eq!(shape.geometry, ShapeGeometry::Rectangle);
    let Some(Fill::Solid(fill)) = shape.fill else {
        panic!("solid fill")
    };
    assert_eq!((fill.r, fill.g, fill.b), (0x33, 0x66, 0xcc));
    let stroke = shape.stroke.as_ref().expect("stroke");
    assert_eq!(
        (stroke.color.r, stroke.color.g, stroke.color.b),
        (0x11, 0x22, 0x33)
    );
    assert_eq!(stroke.width_emu, 18_000);

    let retained = crate::docs::odf::OdfRetainedParts::default();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"<draw:rect text:anchor-type="paragraph" draw:style-name="#));
    assert!(content_out.contains(r##"draw:fill="solid" draw:fill-color="#3366cc""##));
    assert!(content_out.contains(r##"svg:stroke-color="#112233""##));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);

    let semantic = write_odt(&imported.document, OdfExportLimits::default()).unwrap();
    let mut plain = OdtPackage::open(&semantic.bytes, OdfPackageLimits::default()).unwrap();
    let plain_content = String::from_utf8(plain.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(!plain_content.contains("draw:rect"));

    let mut document = imported.document;
    let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &mut paragraph.inlines[0] else {
        panic!("group")
    };
    let GroupChild::Shape(shape) = &mut group.children[0] else {
        panic!("shape")
    };
    shape.fill = Some(Fill::Solid(crate::docs::model::v1::Rgba {
        r: 0x33,
        g: 0x66,
        b: 0xcc,
        a: 0x80,
    }));
    let export =
        write_odt_with_retained_parts(&document, &retained, OdfExportLimits::default()).unwrap();
    assert!(
        export
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odt.export.shape_fill_opacity")
    );
}

#[test]
fn standalone_shape_linear_gradient_round_trips() {
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="G1"/></style:style><draw:gradient draw:name="G1" draw:style="linear" draw:start-color="#ff0000" draw:end-color="#0000ff" draw:start-intensity="100%" draw:end-intensity="100%" draw:angle="300" draw:border="0%"/></office:automatic-styles><office:body><office:text><text:p><draw:rect draw:style-name="gr1" text:anchor-type="paragraph" svg:x="2cm" svg:y="1cm" svg:width="5cm" svg:height="3cm"/></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let bytes = package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ]);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();

    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &paragraph.inlines[0] else {
        panic!("group")
    };
    let [GroupChild::Shape(shape)] = group.children.as_slice() else {
        panic!("one shape child")
    };
    let Some(Fill::Gradient { stops, kind }) = &shape.fill else {
        panic!("gradient fill")
    };
    assert_eq!(
        stops,
        &vec![
            GradientStop {
                position: 0,
                color: crate::docs::model::v1::Rgba {
                    r: 0xff,
                    g: 0,
                    b: 0,
                    a: 255,
                },
            },
            GradientStop {
                position: 100_000,
                color: crate::docs::model::v1::Rgba {
                    r: 0,
                    g: 0,
                    b: 0xff,
                    a: 255,
                },
            },
        ]
    );
    assert_eq!(*kind, GradientKind::Linear { angle: 1_800_000 });

    let retained = crate::docs::odf::OdfRetainedParts::default();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"draw:fill="gradient" draw:fill-gradient-name="grad"#));
    let styles_out = String::from_utf8(out.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(styles_out.contains(r#"<draw:gradient draw:name="grad"#));
    assert!(styles_out.contains(r#"draw:style="linear""#));
    assert!(styles_out.contains(r##"draw:start-color="#ff0000""##));
    assert!(styles_out.contains(r##"draw:end-color="#0000ff""##));
    assert!(styles_out.contains(r#"draw:angle="300""#));
    assert!(
        styles_out.contains(r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0""#)
    );

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);

    let semantic = write_odt(&imported.document, OdfExportLimits::default()).unwrap();
    let mut plain = OdtPackage::open(&semantic.bytes, OdfPackageLimits::default()).unwrap();
    let plain_content = String::from_utf8(plain.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(!plain_content.contains("draw:rect"));
    assert!(!plain_content.contains("draw:gradient"));
    if let Ok(part) = plain.read_part(STYLES_PART) {
        assert!(!String::from_utf8(part).unwrap().contains("draw:gradient"));
    }
}

#[test]
fn standalone_shape_dashed_stroke_round_trips() {
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:stroke="dash" draw:stroke-dash="D1" svg:stroke-width="0.05cm" svg:stroke-color="#112233"/></style:style><draw:stroke-dash draw:name="D1" draw:style="rect" draw:dots1="1" draw:dots1-length="0.4cm" draw:distance="0.3cm"/></office:automatic-styles><office:body><office:text><text:p><draw:rect draw:style-name="gr1" text:anchor-type="paragraph" svg:x="2cm" svg:y="1cm" svg:width="5cm" svg:height="3cm"/></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let bytes = package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ]);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();

    let shape = dashed_shape(&imported.document);
    let stroke = shape.stroke.as_ref().expect("stroke");
    assert_eq!(stroke.dash, Some(DashStyle::Dash));
    assert_eq!(
        (stroke.color.r, stroke.color.g, stroke.color.b),
        (0x11, 0x22, 0x33)
    );
    assert_eq!(stroke.width_emu, 18_000);

    let retained = crate::docs::odf::OdfRetainedParts::default();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"draw:stroke="dash" draw:stroke-dash="dash"#));
    assert!(content_out.contains(r##"svg:stroke-color="#112233""##));
    let styles_out = String::from_utf8(out.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(styles_out.contains(r#"<draw:stroke-dash draw:name="dash"#));
    assert!(styles_out.contains(r#"draw:style="rect""#));
    assert!(styles_out.contains(r#"draw:dots1="1""#));
    assert!(styles_out.contains(r#"draw:dots1-length="0.4000cm""#));
    assert!(styles_out.contains(r#"draw:distance="0.3000cm""#));
    assert!(
        styles_out.contains(r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0""#)
    );

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);

    for variant in [
        DashStyle::Dot,
        DashStyle::Dash,
        DashStyle::LargeDash,
        DashStyle::DashDot,
        DashStyle::LargeDashDot,
        DashStyle::LargeDashDotDot,
        DashStyle::SystemDash,
        DashStyle::SystemDot,
        DashStyle::SystemDashDot,
        DashStyle::SystemDashDotDot,
    ] {
        let mut document = imported.document.clone();
        set_shape_dash(&mut document, Some(variant));
        let export2 =
            write_odt_with_retained_parts(&document, &retained, OdfExportLimits::default())
                .unwrap();
        let mut pkg = OdtPackage::open(&export2.bytes, OdfPackageLimits::default()).unwrap();
        let styles = String::from_utf8(pkg.read_part(STYLES_PART).unwrap()).unwrap();
        assert!(
            styles.contains("<draw:stroke-dash draw:name=\"dash"),
            "variant {variant:?} should emit a stroke-dash def"
        );
        let reimported = pkg.import_document(OdfImportLimits::default()).unwrap();
        assert_eq!(
            dashed_shape(&reimported.document)
                .stroke
                .as_ref()
                .unwrap()
                .dash,
            Some(variant),
            "variant {variant:?} must re-import to the same preset"
        );
        let export3 = write_odt_with_retained_parts(
            &reimported.document,
            &retained,
            OdfExportLimits::default(),
        )
        .unwrap();
        assert_eq!(
            export2.bytes, export3.bytes,
            "variant {variant:?} export must be a fixed point"
        );
    }

    let mut solid_dash = imported.document.clone();
    set_shape_dash(&mut solid_dash, Some(DashStyle::Solid));
    let mut no_dash = imported.document.clone();
    set_shape_dash(&mut no_dash, None);
    let solid_export =
        write_odt_with_retained_parts(&solid_dash, &retained, OdfExportLimits::default()).unwrap();
    let none_export =
        write_odt_with_retained_parts(&no_dash, &retained, OdfExportLimits::default()).unwrap();
    assert_eq!(solid_export.bytes, none_export.bytes);
    let mut solid_pkg = OdtPackage::open(&solid_export.bytes, OdfPackageLimits::default()).unwrap();
    let solid_content = String::from_utf8(solid_pkg.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(solid_content.contains(r#"draw:stroke="solid""#));
    assert!(!solid_content.contains("draw:stroke-dash"));
    if let Ok(part) = solid_pkg.read_part(STYLES_PART) {
        assert!(
            !String::from_utf8(part)
                .unwrap()
                .contains("draw:stroke-dash")
        );
    }

    let semantic = write_odt(&imported.document, OdfExportLimits::default()).unwrap();
    let mut plain = OdtPackage::open(&semantic.bytes, OdfPackageLimits::default()).unwrap();
    let plain_content = String::from_utf8(plain.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(!plain_content.contains("draw:rect"));
    assert!(!plain_content.contains("draw:stroke-dash"));
}

#[test]
fn shapes_differing_only_in_dash_get_distinct_style_names() {
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gd" style:family="graphic"><style:graphic-properties draw:stroke="dash" draw:stroke-dash="D1" svg:stroke-width="0.05cm" svg:stroke-color="#112233"/></style:style><style:style style:name="gs" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.05cm" svg:stroke-color="#112233"/></style:style><draw:stroke-dash draw:name="D1" draw:style="rect" draw:dots1="1" draw:dots1-length="0.4cm" draw:distance="0.3cm"/></office:automatic-styles><office:body><office:text><text:p><draw:rect draw:style-name="gd" text:anchor-type="paragraph" svg:x="2cm" svg:y="1cm" svg:width="5cm" svg:height="3cm"/><draw:rect draw:style-name="gs" text:anchor-type="paragraph" svg:x="9cm" svg:y="1cm" svg:width="5cm" svg:height="3cm"/></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let bytes = package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ]);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();

    let retained = crate::docs::odf::OdfRetainedParts::default();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();

    let names: Vec<&str> = content_out
        .match_indices("draw:style-name=\"")
        .map(|(i, m)| {
            let rest = &content_out[i + m.len()..];
            &rest[..rest.find('"').unwrap()]
        })
        .filter(|n| n.starts_with("gr"))
        .collect();
    assert_eq!(names.len(), 2, "two shape styles referenced");
    assert_ne!(
        names[0], names[1],
        "a dashed and a solid shape must not collide on one style name"
    );

    let reopened = out
        .import_document(OdfImportLimits::default())
        .expect("re-import must not fail on duplicate style names");
    assert_eq!(reopened.document, imported.document);
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

fn dashed_shape(
    document: &crate::docs::model::v1::Document,
) -> &crate::docs::model::v1::GroupShape {
    let BlockNode::Paragraph(paragraph) = &document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &paragraph.inlines[0] else {
        panic!("group")
    };
    let [GroupChild::Shape(shape)] = group.children.as_slice() else {
        panic!("one shape child")
    };
    shape
}

fn set_shape_dash(document: &mut crate::docs::model::v1::Document, dash: Option<DashStyle>) {
    let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &mut paragraph.inlines[0] else {
        panic!("group")
    };
    let [GroupChild::Shape(shape)] = group.children.as_mut_slice() else {
        panic!("one shape child")
    };
    let stroke = shape.stroke.get_or_insert(ShapeStroke {
        color: crate::docs::model::v1::Rgba {
            r: 0x11,
            g: 0x22,
            b: 0x33,
            a: 255,
        },
        width_emu: 18_000,
        dash: None,
        head_end: None,
        tail_end: None,
    });
    stroke.dash = dash;
}

#[test]
fn standalone_shape_radial_gradient_round_trips() {
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="G2"/></style:style><draw:gradient draw:name="G2" draw:style="radial" draw:start-color="#112233" draw:end-color="#aabbcc" draw:angle="0"/></office:automatic-styles><office:body><office:text><text:p><draw:rect draw:style-name="gr1" text:anchor-type="page" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="4cm"/></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let bytes = package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ]);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();

    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &paragraph.inlines[0] else {
        panic!("group")
    };
    let [GroupChild::Shape(shape)] = group.children.as_slice() else {
        panic!("one shape child")
    };
    let Some(Fill::Gradient { stops, kind }) = &shape.fill else {
        panic!("gradient fill")
    };
    assert_eq!(stops.len(), 2);
    assert_eq!(*kind, GradientKind::Radial);

    let retained = crate::docs::odf::OdfRetainedParts::default();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let styles_out = String::from_utf8(out.read_part(STYLES_PART).unwrap()).unwrap();
    assert!(styles_out.contains(r#"draw:style="radial""#));
    assert!(styles_out.contains(r##"draw:start-color="#112233""##));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn solid_fill_style_name_is_independent_of_sibling_gradient() {
    fn solid_style_name(part: &str) -> String {
        let marker = r##"draw:fill="solid" draw:fill-color="#3366cc""##;
        let at = part.find(marker).expect("solid graphic-properties present");
        let before = &part[..at];
        let key = "style:name=\"";
        let name_at = before.rfind(key).expect("style:name before properties") + key.len();
        let rest = &part[name_at..];
        let end = rest.find('"').expect("closing quote");
        rest[..end].to_string()
    }

    fn export_content(content: &[u8]) -> String {
        let manifest = format!(
            r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
        )
        .into_bytes();
        let bytes = package(&[
            Entry {
                name: MIMETYPE_PART,
                bytes: ODT_MIME.as_bytes().to_vec(),
                compression: CompressionMethod::Stored,
                local_extra: false,
            },
            Entry {
                name: MANIFEST_PART,
                bytes: manifest,
                compression: CompressionMethod::Deflated,
                local_extra: false,
            },
            Entry {
                name: CONTENT_PART,
                bytes: content.to_vec(),
                compression: CompressionMethod::Deflated,
                local_extra: false,
            },
        ]);
        let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
            .unwrap()
            .import_document(OdfImportLimits::default())
            .unwrap();
        let retained = crate::docs::odf::OdfRetainedParts::default();
        let export = write_odt_with_retained_parts(
            &imported.document,
            &retained,
            OdfExportLimits::default(),
        )
        .unwrap();
        let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
        String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap()
    }

    let solid_only = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#3366cc"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:rect draw:style-name="gr1" text:anchor-type="paragraph" svg:x="2cm" svg:y="1cm" svg:width="5cm" svg:height="3cm"/></text:p></office:text></office:body></office:document-content>"##;

    let solid_plus_gradient = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#3366cc"/></style:style><style:style style:name="gr2" style:family="graphic"><style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="G1"/></style:style><draw:gradient draw:name="G1" draw:style="linear" draw:start-color="#ff0000" draw:end-color="#0000ff" draw:angle="300"/></office:automatic-styles><office:body><office:text><text:p><draw:rect draw:style-name="gr1" text:anchor-type="paragraph" svg:x="2cm" svg:y="1cm" svg:width="5cm" svg:height="3cm"/><draw:rect draw:style-name="gr2" text:anchor-type="paragraph" svg:x="9cm" svg:y="1cm" svg:width="5cm" svg:height="3cm"/></text:p></office:text></office:body></office:document-content>"##;

    let name_alone = solid_style_name(&export_content(solid_only));
    let name_with_gradient = solid_style_name(&export_content(solid_plus_gradient));
    assert_eq!(
        name_alone, name_with_gradient,
        "a sibling gradient must not change the solid style's synthesized name"
    );
}

#[test]
fn standalone_ellipse_shape_round_trips() {
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#22aa44"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:ellipse draw:style-name="gr1" text:anchor-type="page" svg:x="1cm" svg:y="1cm" svg:width="6cm" svg:height="4cm"/></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let bytes = package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ]);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &paragraph.inlines[0] else {
        panic!("group")
    };
    let [GroupChild::Shape(shape)] = group.children.as_slice() else {
        panic!("one shape child")
    };
    assert_eq!(shape.geometry, ShapeGeometry::Ellipse);

    let retained = crate::docs::odf::OdfRetainedParts::default();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"<draw:ellipse text:anchor-type="page""#));
    assert!(!content_out.contains("draw:rect"));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn standalone_line_shape_round_trips_all_directions() {
    let cases = [
        ("2", "1", "6", "4", false, false),
        ("6", "1", "2", "4", true, false),
        ("2", "4", "6", "1", false, true),
        ("6", "4", "2", "1", true, true),
    ];
    for (x1, y1, x2, y2, exp_flip_h, exp_flip_v) in cases {
        let content = format!(
            r##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.05cm" svg:stroke-color="#000000"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:line draw:style-name="gr1" text:anchor-type="paragraph" svg:x1="{x1}cm" svg:y1="{y1}cm" svg:x2="{x2}cm" svg:y2="{y2}cm"/></text:p></office:text></office:body></office:document-content>"##
        )
        .into_bytes();
        let manifest = format!(
            r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
        )
        .into_bytes();
        let bytes = package(&[
            Entry {
                name: MIMETYPE_PART,
                bytes: ODT_MIME.as_bytes().to_vec(),
                compression: CompressionMethod::Stored,
                local_extra: false,
            },
            Entry {
                name: MANIFEST_PART,
                bytes: manifest,
                compression: CompressionMethod::Deflated,
                local_extra: false,
            },
            Entry {
                name: CONTENT_PART,
                bytes: content,
                compression: CompressionMethod::Deflated,
                local_extra: false,
            },
        ]);
        let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
            .unwrap()
            .import_document(OdfImportLimits::default())
            .unwrap();
        let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
            panic!("paragraph")
        };
        let InlineNode::Group(group) = &paragraph.inlines[0] else {
            panic!("group ({x1},{y1})-({x2},{y2})")
        };
        assert_eq!(group.extent.width_emu, 4 * 360_000);
        assert_eq!(group.extent.height_emu, 3 * 360_000);
        let [GroupChild::Shape(shape)] = group.children.as_slice() else {
            panic!("one shape child")
        };
        assert_eq!(shape.geometry, ShapeGeometry::Line);
        assert_eq!(
            shape.flip_h, exp_flip_h,
            "flip_h for ({x1},{y1})-({x2},{y2})"
        );
        assert_eq!(
            shape.flip_v, exp_flip_v,
            "flip_v for ({x1},{y1})-({x2},{y2})"
        );

        let retained = crate::docs::odf::OdfRetainedParts::default();
        let export = write_odt_with_retained_parts(
            &imported.document,
            &retained,
            OdfExportLimits::default(),
        )
        .unwrap();
        let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
        let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
        assert!(content_out.contains(&format!(
            r#"svg:x1="{x1}.0000cm" svg:y1="{y1}.0000cm" svg:x2="{x2}.0000cm" svg:y2="{y2}.0000cm""#
        )));
        assert!(content_out.contains("<draw:line "));

        let reopened = out.import_document(OdfImportLimits::default()).unwrap();
        assert_eq!(reopened.document, imported.document);
        let reexport = write_odt_with_retained_parts(
            &reopened.document,
            &retained,
            OdfExportLimits::default(),
        )
        .unwrap();
        assert_eq!(reexport.bytes, export.bytes);
    }
}

#[test]
fn multi_child_shape_group_round_trips() {
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#3366cc"/></style:style><style:style style:name="gr2" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.05cm" svg:stroke-color="#000000"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:g text:anchor-type="page" draw:z-index="3"><draw:rect draw:style-name="gr1" svg:x="2cm" svg:y="2cm" svg:width="4cm" svg:height="3cm"/><draw:ellipse draw:style-name="gr1" svg:x="7cm" svg:y="2cm" svg:width="3cm" svg:height="3cm"/><draw:line draw:style-name="gr2" svg:x1="2cm" svg:y1="6cm" svg:x2="10cm" svg:y2="6cm"/></draw:g></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let bytes = package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ]);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &paragraph.inlines[0] else {
        panic!("group")
    };
    assert_eq!(group.children.len(), 3);
    assert_eq!(group.extent.width_emu, 8 * 360_000);
    assert_eq!(group.extent.height_emu, 4 * 360_000);
    let GroupChild::Shape(rect) = &group.children[0] else {
        panic!("rect")
    };
    assert_eq!(rect.geometry, ShapeGeometry::Rectangle);
    assert_eq!(rect.offset.x_emu, 0);
    assert_eq!(rect.offset.y_emu, 0);
    let GroupChild::Shape(ellipse) = &group.children[1] else {
        panic!("ellipse")
    };
    assert_eq!(ellipse.geometry, ShapeGeometry::Ellipse);
    assert_eq!(ellipse.offset.x_emu, 5 * 360_000);
    let GroupChild::Shape(line) = &group.children[2] else {
        panic!("line")
    };
    assert_eq!(line.geometry, ShapeGeometry::Line);

    let retained = crate::docs::odf::OdfRetainedParts::default();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"<draw:g text:anchor-type="page" draw:z-index="3">"#));
    assert!(content_out.contains(r#"<draw:rect draw:style-name="#));
    assert!(content_out.contains(r#"<draw:ellipse draw:style-name="#));
    assert!(content_out.contains(r#"<draw:line draw:style-name="#));
    assert!(!content_out.contains(r#"<draw:rect text:anchor-type"#));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn nested_shape_group_round_trips() {
    const CM: i64 = 360_000;
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#3366cc"/></style:style><style:style style:name="gr2" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.05cm" svg:stroke-color="#000000"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:g text:anchor-type="page" draw:z-index="3"><draw:rect draw:style-name="gr1" svg:x="2cm" svg:y="2cm" svg:width="2cm" svg:height="2cm"/><draw:g><draw:ellipse draw:style-name="gr1" svg:x="10cm" svg:y="10cm" svg:width="2cm" svg:height="2cm"/><draw:line draw:style-name="gr2" svg:x1="10cm" svg:y1="15cm" svg:x2="14cm" svg:y2="15cm"/></draw:g></draw:g></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let bytes = package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ]);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &paragraph.inlines[0] else {
        panic!("group")
    };
    assert_eq!(group.children.len(), 2);
    assert_eq!(group.extent.width_emu, 12 * CM);
    assert_eq!(group.extent.height_emu, 13 * CM);
    let GroupChild::Shape(rect) = &group.children[0] else {
        panic!("rect")
    };
    assert_eq!(rect.geometry, ShapeGeometry::Rectangle);
    assert_eq!(rect.offset.x_emu, 0);
    assert_eq!(rect.offset.y_emu, 0);
    let GroupChild::Group(nested) = &group.children[1] else {
        panic!("nested group")
    };
    assert!(nested.anchor.is_none());
    assert!(nested.relative_height.is_none());
    assert_eq!(nested.transform.offset.x_emu, 8 * CM);
    assert_eq!(nested.transform.offset.y_emu, 8 * CM);
    assert_eq!(nested.extent.width_emu, 4 * CM);
    assert_eq!(nested.extent.height_emu, 5 * CM);
    assert_eq!(nested.transform.child_offset.x_emu, 0);
    assert_eq!(nested.transform.child_extent.width_emu, 4 * CM);
    assert_eq!(nested.children.len(), 2);
    let GroupChild::Shape(ellipse) = &nested.children[0] else {
        panic!("ellipse")
    };
    assert_eq!(ellipse.geometry, ShapeGeometry::Ellipse);
    assert_eq!(ellipse.offset.x_emu, 0);
    assert_eq!(ellipse.offset.y_emu, 0);
    let GroupChild::Shape(line) = &nested.children[1] else {
        panic!("line")
    };
    assert_eq!(line.geometry, ShapeGeometry::Line);
    assert_eq!(line.offset.x_emu, 0);
    assert_eq!(line.offset.y_emu, 5 * CM);

    let retained = crate::docs::odf::OdfRetainedParts::default();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"<draw:g text:anchor-type="page" draw:z-index="3">"#));
    assert_eq!(content_out.matches("<draw:g").count(), 2);
    assert_eq!(content_out.matches("</draw:g>").count(), 2);
    assert!(content_out.contains("<draw:g>"));
    assert!(content_out.contains(r#"<draw:ellipse draw:style-name="#));
    assert!(content_out.contains(r#"<draw:line draw:style-name="#));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn group_picture_child_round_trips() {
    const CM: i64 = 360_000;
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#3366cc"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:g text:anchor-type="page" draw:z-index="3"><draw:rect draw:style-name="gr1" svg:x="2cm" svg:y="2cm" svg:width="4cm" svg:height="3cm"/><draw:frame svg:x="7cm" svg:y="2cm" svg:width="2cm" svg:height="2cm"><draw:image xlink:href="Pictures/logo.png"/></draw:frame></draw:g></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let image_bytes = b"\x89PNG\r\n\x1a\nLOGO".to_vec();
    let bytes = image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/logo.png" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/logo.png",
            bytes: image_bytes.clone(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();

    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &paragraph.inlines[0] else {
        panic!("group")
    };
    assert_eq!(group.children.len(), 2);
    assert_eq!(group.extent.width_emu, 7 * CM);
    assert_eq!(group.extent.height_emu, 3 * CM);
    let GroupChild::Shape(rect) = &group.children[0] else {
        panic!("rect")
    };
    assert_eq!(rect.geometry, ShapeGeometry::Rectangle);
    assert_eq!(rect.offset.x_emu, 0);
    let GroupChild::Picture(picture) = &group.children[1] else {
        panic!("picture")
    };
    assert_eq!(picture.offset.x_emu, 5 * CM);
    assert_eq!(picture.offset.y_emu, 0);
    assert_eq!(picture.extent.width_emu, 2 * CM);
    assert_eq!(picture.extent.height_emu, 2 * CM);
    let media = imported
        .document
        .definitions()
        .media
        .get(&picture.media)
        .expect("group picture media reference");
    assert_eq!(media.part_name, "Pictures/logo.png");

    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"<draw:g text:anchor-type="page" draw:z-index="3">"#));
    assert!(content_out.contains(r#"<draw:rect draw:style-name="#));
    assert!(content_out.contains(
        r#"<draw:frame svg:x="7.0000cm" svg:y="2.0000cm" svg:width="2.0000cm" svg:height="2.0000cm"><draw:image xlink:href="Pictures/logo.png"/></draw:frame>"#
    ));
    assert_eq!(out.read_part("Pictures/logo.png").unwrap(), image_bytes);

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let retained2 = out
        .retained_media_parts(&reopened.document, OdfImportLimits::default())
        .unwrap();
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained2, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);

    let plain = write_odt(&imported.document, OdfExportLimits::default()).unwrap();
    let mut plain_pkg = OdtPackage::open(&plain.bytes, OdfPackageLimits::default()).unwrap();
    let plain_content = String::from_utf8(plain_pkg.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(!plain_content.contains("<draw:g"));
    assert!(!plain_content.contains("draw:image"));
    assert!(plain_pkg.read_part("Pictures/logo.png").is_err());
}

#[test]
fn group_with_unavailable_picture_keeps_sibling_shapes() {
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#3366cc"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:g text:anchor-type="page" draw:z-index="3"><draw:rect draw:style-name="gr1" svg:x="2cm" svg:y="2cm" svg:width="4cm" svg:height="3cm"/><draw:ellipse draw:style-name="gr1" svg:x="7cm" svg:y="2cm" svg:width="3cm" svg:height="3cm"/><draw:frame svg:x="2cm" svg:y="9cm" svg:width="2cm" svg:height="2cm"><draw:image xlink:href="Pictures/logo.png"/></draw:frame></draw:g></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let bytes = image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/logo.png" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/logo.png",
            bytes: b"\x89PNG\r\n\x1a\nLOGO".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(group) = &paragraph.inlines[0] else {
        panic!("group")
    };
    assert_eq!(group.children.len(), 3);

    let retained = crate::docs::odf::OdfRetainedParts::default();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(
        content_out.contains("<draw:g"),
        "the group survives with its healthy shapes"
    );
    assert!(content_out.contains("<draw:rect"), "the rect survives");
    assert!(
        content_out.contains("<draw:ellipse"),
        "the ellipse survives"
    );
    assert!(!content_out.contains("draw:image"));
    assert!(!content_out.contains("draw:frame"));
    assert!(out.read_part("Pictures/logo.png").is_err());

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    let BlockNode::Paragraph(reparagraph) = &reopened.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::Group(regroup) = &reparagraph.inlines[0] else {
        panic!("group")
    };
    assert_eq!(regroup.children.len(), 2, "only the two shapes remain");
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn oversized_group_bbox_drops_group_not_document() {
    let content = br##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.4"><office:body><office:text><text:p>Normal text</text:p><text:p><draw:g text:anchor-type="page"><draw:rect svg:x="0cm" svg:y="0cm" svg:width="75000000cm" svg:height="1cm"/><draw:rect svg:x="75000000cm" svg:y="0cm" svg:width="75000000cm" svg:height="1cm"/></draw:g></text:p></office:text></office:body></office:document-content>"##.to_vec();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" m:version="1.4"><m:file-entry m:full-path="/" m:media-type="{ODT_MIME}" m:version="1.4"/><m:file-entry m:full-path="content.xml" m:media-type="text/xml"/></m:manifest>"#
    )
    .into_bytes();
    let bytes = package(&[
        Entry {
            name: MIMETYPE_PART,
            bytes: ODT_MIME.as_bytes().to_vec(),
            compression: CompressionMethod::Stored,
            local_extra: false,
        },
        Entry {
            name: MANIFEST_PART,
            bytes: manifest,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
        Entry {
            name: CONTENT_PART,
            bytes: content,
            compression: CompressionMethod::Deflated,
            local_extra: false,
        },
    ]);
    let imported = OdtPackage::open(&bytes, OdfPackageLimits::default())
        .unwrap()
        .import_document(OdfImportLimits::default())
        .unwrap();
    assert!(
        imported
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odf.draw.group-oversized")
    );
    let BlockNode::Paragraph(first) = &imported.document.body()[0] else {
        panic!("first paragraph")
    };
    let InlineNode::Run(run) = &first.inlines[0] else {
        panic!("run")
    };
    assert_eq!(run.text, "Normal text");
    let BlockNode::Paragraph(second) = &imported.document.body()[1] else {
        panic!("second paragraph")
    };
    assert!(second.inlines.is_empty());
}

#[test]
fn floating_anchor_alignment_positioning_round_trips() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.4"><office:automatic-styles><style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:horizontal-pos="center" style:vertical-pos="top"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:frame draw:style-name="fr1" text:anchor-type="page" svg:x="0cm" svg:y="0cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let BlockNode::Paragraph(paragraph) = &imported.document.body()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    assert_eq!(
        anchored.anchor.horizontal.position,
        HorizontalPosition::Align(crate::docs::model::v1::HorizontalAlign::Center)
    );
    assert_eq!(
        anchored.anchor.vertical.position,
        VerticalPosition::Align(crate::docs::model::v1::VerticalAlign::Top)
    );

    let retained = package
        .retained_media_parts(&imported.document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&imported.document, &retained, OdfExportLimits::default())
            .unwrap();
    let mut out = OdtPackage::open(&export.bytes, OdfPackageLimits::default()).unwrap();
    let content_out = String::from_utf8(out.read_part(CONTENT_PART).unwrap()).unwrap();
    assert!(content_out.contains(r#"style:horizontal-pos="center" style:vertical-pos="top""#));

    let reopened = out.import_document(OdfImportLimits::default()).unwrap();
    assert_eq!(reopened.document, imported.document);
    let retained2 = out
        .retained_media_parts(&reopened.document, OdfImportLimits::default())
        .unwrap();
    let reexport =
        write_odt_with_retained_parts(&reopened.document, &retained2, OdfExportLimits::default())
            .unwrap();
    assert_eq!(reexport.bytes, export.bytes);
}

#[test]
fn floating_anchor_vertical_inside_align_is_reported() {
    let content = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.4"><office:body><office:text><text:p><draw:frame text:anchor-type="page" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/pic.dat"/></draw:frame></text:p></office:text></office:body></office:document-content>"#.to_vec();
    let bytes = image_package(
        content,
        r#"<m:file-entry m:full-path="Pictures/pic.dat" m:media-type="image/png"/>"#,
        &[Entry {
            name: "Pictures/pic.dat",
            bytes: b"\x89PNG\r\n".to_vec(),
            compression: CompressionMethod::Deflated,
            local_extra: false,
        }],
    );
    let mut package = OdtPackage::open(&bytes, OdfPackageLimits::default()).unwrap();
    let imported = package.import_document(OdfImportLimits::default()).unwrap();
    let mut document = imported.document;
    let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
        panic!("paragraph")
    };
    let InlineNode::AnchoredDrawing(anchored) = &mut paragraph.inlines[0] else {
        panic!("anchored drawing")
    };
    anchored.anchor.vertical.position =
        VerticalPosition::Align(crate::docs::model::v1::VerticalAlign::Inside);
    let retained = package
        .retained_media_parts(&document, OdfImportLimits::default())
        .unwrap();
    let export =
        write_odt_with_retained_parts(&document, &retained, OdfExportLimits::default()).unwrap();
    assert!(
        export
            .report
            .entries
            .iter()
            .any(|entry| entry.feature == "odt.export.anchor_vertical_align")
    );
}
