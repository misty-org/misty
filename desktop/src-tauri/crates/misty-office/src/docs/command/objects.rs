// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::table_structure::MintId;
use crate::docs::edit::{Operation, Pos, find_shape, refused, surface_block_lists};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, CROP_FULL, CropRect, Document, Drawing, DrawingAnchor, Extent, Fill, InlineNode,
    LockFlags, MAX_EMU, MediaId, MediaReference, ObjectLocks, Rgba, ShapeStroke, WrapMode,
    contained_inlines,
};
use crate::docs::model::v1::{DashStyle, LineEnd};
use crate::docs::model::v1::{GradientKind, GradientStop};

fn next(ids: MintId<'_>) -> Result<NodeId, String> {
    ids().ok_or_else(|| "id space exhausted".to_owned())
}

pub const NOT_FLOATING_WRAP: &str = refused!(
    "object.not-floating-wrap",
    "Only a floating object has text wrapping to change."
);

#[must_use]
pub fn image_part_type(mime: &str) -> Option<(&'static str, &'static str)> {
    Some(match mime.to_ascii_lowercase().as_str() {
        "image/png" => ("image/png", "png"),
        "image/jpeg" | "image/jpg" => ("image/jpeg", "jpeg"),
        "image/gif" => ("image/gif", "gif"),
        "image/bmp" | "image/x-ms-bmp" => ("image/bmp", "bmp"),
        "image/tiff" => ("image/tiff", "tiff"),
        "image/webp" => ("image/webp", "webp"),
        _ => return None,
    })
}

#[derive(Clone, Debug)]
pub struct Picture {
    pub operations: Vec<Operation>,
    pub part_name: String,
    pub drawing: NodeId,
}

pub fn insert_picture(
    at: Pos,
    mime: &str,
    width: i64,
    height: i64,
    ids: MintId<'_>,
) -> Result<Picture, String> {
    let (media_type, ext) =
        image_part_type(mime).ok_or_else(|| format!("unsupported image type {mime:?}"))?;
    for (value, label) in [(width, "width"), (height, "height")] {
        if !(1..=MAX_EMU).contains(&value) {
            return Err(format!("{label} is out of bounds"));
        }
    }
    let media_seq = next(ids)?;
    let drawing_id = next(ids)?;
    let media = MediaId::new(media_seq);
    let part_name = format!("word/media/editor-{media_seq}.{ext}");
    let reference = MediaReference {
        relationship_id: format!("rIdEditorImg{media_seq}"),
        media_type: media_type.to_owned(),
        part_name: part_name.clone(),
    };
    let drawing = Drawing {
        hyperlink: None,
        opacity: None,
        id: drawing_id,
        media,
        extent: Some(Extent {
            width_emu: width,
            height_emu: height,
        }),
        descr: None,
        crop: None,
        border: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
    };
    let locks = ObjectLocks {
        frame: LockFlags {
            no_change_aspect: true,
            ..LockFlags::default()
        },
        object: LockFlags::default(),
    };
    Ok(Picture {
        operations: vec![
            Operation::SetMediaReference {
                id: media,
                reference: Some(Box::new(reference)),
            },
            Operation::InsertInlineObject {
                at,
                node: Box::new(InlineNode::Drawing(Box::new(drawing))),
            },
            Operation::SetObjectLocks {
                object: drawing_id,
                locks,
            },
        ],
        part_name,
        drawing: drawing_id,
    })
}

#[must_use]
pub fn pixel_size(media_type: &str, bytes: &[u8]) -> Option<(u32, u32)> {
    let be16 = |at: usize| {
        Some(u32::from(u16::from_be_bytes([
            *bytes.get(at)?,
            *bytes.get(at + 1)?,
        ])))
    };
    let le16 = |at: usize| {
        Some(u32::from(u16::from_le_bytes([
            *bytes.get(at)?,
            *bytes.get(at + 1)?,
        ])))
    };
    let be32 = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let le32 = |at: usize| Some(i32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let size = match media_type {
        "image/png" => (be32(16)?, be32(20)?),
        "image/gif" => (le16(6)?, le16(8)?),
        "image/bmp" => (le32(18)?.unsigned_abs(), le32(22)?.unsigned_abs()),
        "image/jpeg" => {
            let mut at = 2usize;
            loop {
                if *bytes.get(at)? != 0xFF {
                    return None;
                }
                let marker = *bytes.get(at + 1)?;
                let length = be16(at + 2)? as usize;
                if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
                    break (be16(at + 7)?, be16(at + 5)?);
                }
                at = at.checked_add(2 + length)?;
            }
        }
        _ => return None,
    };
    (size.0 > 0 && size.1 > 0).then_some(size)
}

#[must_use]
pub fn pixels_to_emu(pixels: u32) -> i64 {
    i64::from(pixels) * 9_525
}

#[must_use]
pub fn anchor_in_blocks(blocks: &[BlockNode], object: NodeId) -> Option<DrawingAnchor> {
    let mut found = None;
    visit_anchors_in_blocks(blocks, &mut |id, anchor| {
        if id == object
            && let Some(anchor) = anchor
        {
            found = Some(anchor.clone());
            true
        } else {
            false
        }
    });
    found
}

pub fn visit_anchors_in_blocks(
    blocks: &[BlockNode],
    visit: &mut dyn FnMut(NodeId, Option<&DrawingAnchor>) -> bool,
) -> bool {
    for block in blocks {
        let stop = match block {
            BlockNode::Paragraph(paragraph) => visit_anchors_in_inlines(&paragraph.inlines, visit),
            BlockNode::Table(table) => table.rows.iter().any(|row| {
                row.cells
                    .iter()
                    .any(|cell| visit_anchors_in_blocks(&cell.blocks, visit))
            }),
            BlockNode::Sdt(sdt) => visit_anchors_in_blocks(&sdt.blocks, visit),
            BlockNode::AltChunk(_) => false,
        };
        if stop {
            return true;
        }
    }
    false
}

fn visit_anchors_in_inlines(
    inlines: &[InlineNode],
    visit: &mut dyn FnMut(NodeId, Option<&DrawingAnchor>) -> bool,
) -> bool {
    for inline in inlines {
        let stop = match inline {
            InlineNode::AnchoredDrawing(drawing) => visit(drawing.id, Some(&drawing.anchor)),
            InlineNode::TextBox(text_box) => {
                visit(text_box.id, text_box.anchor.as_ref())
                    || visit_anchors_in_blocks(&text_box.blocks, visit)
            }
            InlineNode::Group(group) => visit(group.id, group.anchor.as_ref()),
            InlineNode::EmbeddedObject(embedded) => visit(embedded.id, embedded.anchor.as_ref()),
            other => contained_inlines(other)
                .is_some_and(|nested| visit_anchors_in_inlines(nested, visit)),
        };
        if stop {
            return true;
        }
    }
    false
}

#[must_use]
pub fn anchor_of(document: &Document, object: NodeId) -> Option<DrawingAnchor> {
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| anchor_in_blocks(blocks, object))
}

pub fn wrapped(mut anchor: DrawingAnchor, mode: &str) -> Result<DrawingAnchor, String> {
    match mode {
        "square" => anchor.wrap = WrapMode::Square,
        "tight" => anchor.wrap = WrapMode::Tight,
        "through" => anchor.wrap = WrapMode::Through,
        "topAndBottom" | "top_and_bottom" => anchor.wrap = WrapMode::TopAndBottom,
        "behind" => {
            anchor.wrap = WrapMode::None;
            anchor.behind_doc = true;
        }
        "front" => {
            anchor.wrap = WrapMode::None;
            anchor.behind_doc = false;
        }
        _ => return Err(format!("unknown wrap mode: {mode}")),
    }
    Ok(anchor)
}

pub fn set_wrap(document: &Document, object: NodeId, mode: &str) -> Result<Vec<Operation>, String> {
    let anchor = anchor_of(document, object).ok_or_else(|| NOT_FLOATING_WRAP.to_owned())?;
    Ok(vec![Operation::SetAnchor {
        object,
        anchor: Box::new(wrapped(anchor, mode)?),
    }])
}

pub fn set_extent(object: NodeId, width: i64, height: i64) -> Result<Vec<Operation>, String> {
    for (value, label) in [(width, "width"), (height, "height")] {
        if !(1..=MAX_EMU).contains(&value) {
            return Err(format!("{label} is out of bounds"));
        }
    }
    Ok(vec![Operation::SetExtent {
        object,
        extent: Some(Extent {
            width_emu: width,
            height_emu: height,
        }),
    }])
}

#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn crop_edge(fraction: f64) -> i32 {
    (fraction * f64::from(CROP_FULL)).round() as i32
}

#[must_use]
pub fn crop(insets: [f64; 4]) -> CropRect {
    CropRect {
        left: crop_edge(insets[0]),
        top: crop_edge(insets[1]),
        right: crop_edge(insets[2]),
        bottom: crop_edge(insets[3]),
    }
}

#[must_use]
pub fn set_crop(object: NodeId, crop: Option<CropRect>) -> Vec<Operation> {
    vec![Operation::SetImageCrop { object, crop }]
}

#[must_use]
pub fn set_alt_text(object: NodeId, descr: Option<String>) -> Vec<Operation> {
    vec![Operation::SetObjectDescr { object, descr }]
}

#[must_use]
pub fn delete_object(object: NodeId) -> Vec<Operation> {
    vec![Operation::DeleteObject { object }]
}

#[must_use]
pub fn opaque(rgb: crate::docs::model::v1::RgbColor) -> Rgba {
    Rgba {
        r: rgb.r,
        g: rgb.g,
        b: rgb.b,
        a: 255,
    }
}

#[must_use]
pub fn set_shape_fill(shape: NodeId, color: Option<Rgba>) -> Vec<Operation> {
    vec![Operation::SetShapeFill {
        shape,
        fill: color.map(Fill::Solid),
    }]
}

#[must_use]
pub fn set_shape_gradient(
    shape: NodeId,
    from: Rgba,
    to: Rgba,
    angle_degrees: Option<f64>,
) -> Vec<Operation> {
    let kind = match angle_degrees {
        #[allow(clippy::cast_possible_truncation)]
        Some(degrees) if degrees.is_finite() => GradientKind::Linear {
            angle: (degrees.rem_euclid(360.0) * 60_000.0).round() as i32,
        },
        _ => GradientKind::Radial,
    };
    vec![Operation::SetShapeFill {
        shape,
        fill: Some(Fill::Gradient {
            stops: vec![
                GradientStop {
                    position: 0,
                    color: from,
                },
                GradientStop {
                    position: 100_000,
                    color: to,
                },
            ],
            kind,
        }),
    }]
}

#[must_use]
pub fn stroke_base(current: Option<ShapeStroke>, width_emu: Option<f64>) -> ShapeStroke {
    const HAIRLINE_EMU: i64 = 9_525;
    let base = current.unwrap_or(ShapeStroke {
        color: Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        },
        width_emu: HAIRLINE_EMU,
        dash: None,
        head_end: None,
        tail_end: None,
    });
    ShapeStroke {
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        width_emu: width_emu.map_or(base.width_emu, |w| w.clamp(0.0, MAX_EMU as f64) as i64),
        ..base
    }
}

#[must_use]
pub fn set_shape_outline(
    document: &Document,
    shape: NodeId,
    color: Option<Rgba>,
    width_emu: Option<f64>,
) -> Vec<Operation> {
    let current = match find_shape(document, shape) {
        Some(found) => found.stroke,
        None => crate::docs::edit::picture_border(document, shape).flatten(),
    };
    let stroke = match color {
        Some(color) => Some(ShapeStroke {
            color,
            ..stroke_base(current, width_emu)
        }),
        None if width_emu.is_some() => Some(stroke_base(current, width_emu)),
        None => None,
    };
    vec![Operation::SetShapeStroke { shape, stroke }]
}

#[must_use]
pub fn set_shape_outline_style(
    document: &Document,
    shape: NodeId,
    dash: Option<Option<DashStyle>>,
    head_end: Option<Option<LineEnd>>,
    tail_end: Option<Option<LineEnd>>,
) -> Vec<Operation> {
    let current = match find_shape(document, shape) {
        Some(found) => found.stroke,
        None => crate::docs::edit::picture_border(document, shape).flatten(),
    };
    let base = stroke_base(current, None);
    let stroke = ShapeStroke {
        dash: dash.unwrap_or(base.dash),
        head_end: head_end.unwrap_or(base.head_end),
        tail_end: tail_end.unwrap_or(base.tail_end),
        ..base
    };
    vec![Operation::SetShapeStroke {
        shape,
        stroke: Some(stroke),
    }]
}
