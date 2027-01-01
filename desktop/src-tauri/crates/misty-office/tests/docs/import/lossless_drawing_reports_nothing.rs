// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;
use std::io::{Cursor, Write};

use misty_office::docs::import::{ImportConfig, ImportMode, import_package};
use misty_office::docs::model::v1::{BlockNode, Document, InlineNode};
use misty_office::docs::ooxml::{DocxPackage, PackageLimits};

const CONTENT_TYPES: &[u8] = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
const ROOT_RELS: &[u8] = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const DOCUMENT_RELS: &[u8] = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/></Relationships>"#;

const NS: &str = concat!(
    r#" xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#,
    r#" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#,
    r#" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing""#,
    r#" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#,
    r#" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#,
    r#" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#,
);

const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

const EXTENT_CX: i64 = 914_400;
const EXTENT_CY: i64 = 457_200;

fn picture_document(off: (i64, i64), ext: (i64, i64), preset: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document{NS}><w:body><w:p><w:r><w:drawing>
  <wp:inline distT="0" distB="0" distL="0" distR="0">
    <wp:extent cx="{EXTENT_CX}" cy="{EXTENT_CY}"/>
    <wp:effectExtent l="0" t="0" r="0" b="0"/>
    <wp:docPr id="1"/>
    <wp:cNvGraphicFramePr><a:graphicFrameLocks/></wp:cNvGraphicFramePr>
    <a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
      <pic:pic>
        <pic:nvPicPr><pic:cNvPr id="1"/><pic:cNvPicPr/></pic:nvPicPr>
        <pic:blipFill><a:blip r:embed="rId9"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>
        <pic:spPr>
          <a:xfrm><a:off x="{off_x}" y="{off_y}"/><a:ext cx="{ext_cx}" cy="{ext_cy}"/></a:xfrm>
          <a:prstGeom prst="{preset}"><a:avLst/></a:prstGeom>
        </pic:spPr>
      </pic:pic>
    </a:graphicData></a:graphic>
  </wp:inline>
</w:drawing></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>
</w:body></w:document>"#,
        off_x = off.0,
        off_y = off.1,
        ext_cx = ext.0,
        ext_cy = ext.1,
    )
}

fn five_move_commands_and_no_revisions() -> String {
    let moves: String = (0..5)
        .map(|i| format!(r#"<a:moveTo><a:pt x="{i}00" y="{i}00"/></a:moveTo>"#))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document{NS}><w:body><w:p><w:r><w:drawing>
  <wp:inline distT="0" distB="0" distL="0" distR="0">
    <wp:extent cx="{EXTENT_CX}" cy="{EXTENT_CY}"/>
    <wp:docPr id="1"/>
    <a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
      <wps:wsp>
        <wps:cNvSpPr/>
        <wps:spPr>
          <a:xfrm><a:off x="0" y="0"/><a:ext cx="{EXTENT_CX}" cy="{EXTENT_CY}"/></a:xfrm>
          <a:custGeom><a:avLst/><a:pathLst><a:path w="1000" h="1000">{moves}</a:path></a:pathLst></a:custGeom>
        </wps:spPr>
        <wps:txbx><w:txbxContent><w:p><w:r><w:t>Outline</w:t></w:r></w:p></w:txbxContent></wps:txbx>
        <wps:bodyPr/>
      </wps:wsp>
    </a:graphicData></a:graphic>
  </wp:inline>
</w:drawing></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>
</w:body></w:document>"#
    )
}

fn package(document: &str) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS),
        ("word/media/image1.png", PNG),
    ] {
        writer.start_file(name, options).expect("a zip entry");
        writer.write_all(bytes).expect("a written entry");
    }
    writer.finish().expect("a finished zip").into_inner()
}

struct Imported {
    document: Document,
    features: BTreeSet<String>,
}

fn import(document: &str) -> Imported {
    let bytes = package(document);
    let mut package =
        DocxPackage::open(&bytes, PackageLimits::default()).expect("the package is admitted");
    let import = import_package(
        &mut package,
        ImportConfig {
            mode: ImportMode::Semantic,
            ..ImportConfig::default()
        },
    )
    .expect("the document imports");
    Imported {
        features: import
            .report
            .entries
            .iter()
            .map(|entry| entry.feature.clone())
            .collect(),
        document: import.document,
    }
}

fn revision_kinds(document: &Document) -> Vec<String> {
    fn walk(blocks: &[BlockNode], out: &mut Vec<String>) {
        for block in blocks {
            match block {
                BlockNode::Paragraph(paragraph) => {
                    for inline in &paragraph.inlines {
                        if let InlineNode::Revision(revision) = inline {
                            out.push(format!("{:?}", revision.kind));
                        }
                    }
                }
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            walk(&cell.blocks, out);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(document.body(), &mut out);
    out
}

#[test]
fn a_custom_geometry_path_command_is_not_a_tracked_move() {
    let imported = import(&five_move_commands_and_no_revisions());

    assert!(
        revision_kinds(&imported.document).is_empty(),
        "a document with no tracked change imported with these revisions: {:?}",
        revision_kinds(&imported.document),
    );

    // And in the report, where it was counted: five findings named `moveTo`.
    for misattributed in ["moveTo", "moveFrom", "ins", "del"] {
        assert!(
            !imported.features.contains(misattributed),
            "a shape's outline was charged to the tracked-revision arm as \
             `{misattributed}`: {:?}",
            imported.features,
        );
    }

    assert!(
        imported.features.contains("custGeom"),
        "the geometry left the modelled subset and nothing said so: {:?}",
        imported.features,
    );
}

#[test]
fn a_lone_pictures_identity_transform_and_rectangular_frame_report_nothing() {
    let imported = import(&picture_document((0, 0), (EXTENT_CX, EXTENT_CY), "rect"));
    assert!(
        matches!(
            imported.document.body().first(),
            Some(BlockNode::Paragraph(paragraph))
                if matches!(paragraph.inlines.first(), Some(InlineNode::Drawing(_)))
        ),
        "the fixture did not import as a picture: {:?}",
        imported.document.body().first(),
    );
    assert!(
        imported.features.is_empty(),
        "a picture that lost nothing reported: {:?}",
        imported.features,
    );
}

#[test]
fn a_lone_pictures_real_transform_and_shaped_frame_are_each_reported() {
    for (what, document, expected) in [
        (
            "a translated image",
            picture_document((114_300, 0), (EXTENT_CX, EXTENT_CY), "rect"),
            "off",
        ),
        (
            "a frame sized unlike the drawing",
            picture_document((0, 0), (EXTENT_CX / 2, EXTENT_CY), "rect"),
            "ext",
        ),
        (
            "an ellipse-cropped image",
            picture_document((0, 0), (EXTENT_CX, EXTENT_CY), "ellipse"),
            "prstGeom",
        ),
    ] {
        let imported = import(&document);
        assert!(
            imported.features.contains(expected),
            "{what} was dropped in silence; expected `{expected}` in: {:?}",
            imported.features,
        );
    }
}

fn text_box_document(floating: bool, off_x: i64) -> String {
    let frame_open = if floating {
        r#"<wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="251659264" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV>"#
    } else {
        r#"<wp:inline distT="0" distB="0" distL="0" distR="0">"#
    };
    let wrap = if floating {
        r#"<wp:wrapSquare wrapText="bothSides"/>"#
    } else {
        ""
    };
    let frame_close = if floating {
        "</wp:anchor>"
    } else {
        "</wp:inline>"
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document{NS} xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:v="urn:schemas-microsoft-com:vml" mc:Ignorable="wps"><w:body><w:p><w:r>
<mc:AlternateContent><mc:Choice Requires="wps"><w:drawing>
  {frame_open}
    <wp:extent cx="{EXTENT_CX}" cy="{EXTENT_CY}"/>
    <wp:effectExtent l="0" t="0" r="0" b="0"/>
    {wrap}
    <wp:docPr id="1" name="Text Box 1"/>
    <wp:cNvGraphicFramePr/>
    <a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
      <wps:wsp>
        <wps:cNvSpPr txBox="1"/>
        <wps:spPr>
          <a:xfrm><a:off x="{off_x}" y="0"/><a:ext cx="{EXTENT_CX}" cy="{EXTENT_CY}"/></a:xfrm>
          <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
          <a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill>
          <a:ln w="6350"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln>
        </wps:spPr>
        <wps:txbx><w:txbxContent><w:p><w:r><w:t>Boxed words</w:t></w:r></w:p></w:txbxContent></wps:txbx>
        <wps:bodyPr rot="0" vert="horz" wrap="square" lIns="91440" tIns="45720" rIns="91440" bIns="45720" anchor="t" anchorCtr="0"><a:noAutofit/></wps:bodyPr>
      </wps:wsp>
    </a:graphicData></a:graphic>
  {frame_close}
</w:drawing></mc:Choice><mc:Fallback><w:pict><v:shape style="width:72pt;height:36pt" stroked="t"><v:textbox><w:txbxContent><w:p><w:r><w:t>Boxed words</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent>
</w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>
</w:body></w:document>"#
    )
}

fn first_text_box(document: &Document) -> Option<&misty_office::docs::model::v1::TextBox> {
    match document.body().first() {
        Some(BlockNode::Paragraph(paragraph)) => {
            paragraph.inlines.iter().find_map(|inline| match inline {
                InlineNode::TextBox(text_box) => Some(text_box.as_ref()),
                _ => None,
            })
        }
        _ => None,
    }
}

#[test]
fn a_text_box_drawing_is_modelled_and_reports_nothing() {
    for floating in [false, true] {
        let imported = import(&text_box_document(floating, 0));
        let text_box = first_text_box(&imported.document)
            .unwrap_or_else(|| panic!("the text box (floating {floating}) is not in the model"));
        assert_eq!(text_box.anchor.is_some(), floating, "placement");
        assert!(
            imported.features.is_empty(),
            "a text box (floating {floating}) that lost nothing reported: {:?}",
            imported.features,
        );
    }
}

#[test]
fn a_text_boxs_real_translation_is_reported() {
    for floating in [false, true] {
        let imported = import(&text_box_document(floating, 114_300));
        assert!(
            imported.features.contains("off"),
            "a translated text box (floating {floating}) was dropped in silence: {:?}",
            imported.features,
        );
    }
}
