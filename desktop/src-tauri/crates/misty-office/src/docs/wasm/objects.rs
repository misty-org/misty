use crate::docs::edit::refused;
use crate::docs::edit::{Operation, Pos, find_paragraph_any};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    AnchorHorizontal, AnchorVertical, AnchoredDrawing, BlockNode, DrawingAnchor, Extent,
    GroupChild, GroupPicture, GroupTextBox, GroupTransform, HorizontalAlign, HorizontalAnchor,
    HorizontalPosition, InlineNode, MAX_EMU, Paragraph, ParagraphProperties, PointEmu,
    ShapeGeometry, TextBox, TextBoxBodyProperties, VerticalAlign, VerticalAnchor, VerticalPosition,
    WordprocessingGroup, WrapDistances, WrapMode,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{EMU_PER_TWIP_I64, EditResult, HistoryKind, WasmDocument, to_js};

pub(crate) const NOT_AN_OBJECT: &str = refused!(
    "object.not-selectable",
    "This isn't a picture, shape or text box, so there is nothing to change here."
);

const NOT_A_GROUP: &str = refused!(
    "object.not-a-group",
    "This isn't a group, so there is nothing to ungroup."
);

pub(crate) const GROUP_NOT_FLOATING: &str = refused!(
    "object.group-not-floating",
    "This group is in the line of text rather than floating, so it has no anchor to \
     change. Give it a text wrap first."
);

const GROUP_EMPTY: &str = refused!(
    "object.group-empty",
    "This group has no members, so there is nothing to ungroup."
);

const GROUP_IN_WRAPPER: &str = refused!(
    "object.group-in-wrapper",
    "An object inside a link, a content control or another group cannot be grouped or \
     ungrouped on its own. Take it out of the one around it first."
);

pub(crate) const GROUP_UNBOUNDED: &str = refused!(
    "object.group-unbounded",
    "A group here has no member with a size of its own, so its position cannot be \
     worked out."
);

const GROUP_UNPLACED: &str = refused!(
    "object.group-unplaced",
    "One of these objects is not laid out on the page yet, so it cannot be grouped."
);

const GROUP_PARTLY_UNPLACED: &str = refused!(
    "object.group-partly-unplaced",
    "Part of this group is not laid out on a page, so ungrouping it would move its \
     members."
);

const GROUP_NOT_SIBLING: &str = refused!(
    "object.group-not-sibling",
    "Objects can only be grouped when they are anchored to the same paragraph."
);

const GROUP_INLINE: &str = refused!(
    "object.group-inline",
    "Only floating objects can be grouped. An object that sits in line with text has to \
     be given a text wrap first."
);

const GROUP_ACROSS_PAGES: &str = refused!(
    "object.group-across-pages",
    "Objects on different pages cannot be grouped."
);

const GROUP_TOO_FEW: &str = refused!(
    "object.group-too-few",
    "Select at least two objects to group."
);

const GROUP_MEMBER_MISSING: &str = refused!(
    "object.group-member-missing",
    "One of these objects is no longer in the document, so they cannot be grouped."
);

pub(crate) const NOT_A_GROUP_CHILD: &str = refused!(
    "object.not-group-child",
    "This isn't a shape inside a group, so that change doesn't apply to it."
);

pub(crate) const LONE_SHAPE_INLINE: &str = refused!(
    "object.lone-shape-inline",
    "This shape sits in the line of text, so it has no position to drag. Give it a text \
     wrap first."
);

const FREEFORM_NO_TEXT: &str = refused!(
    "object.freeform-no-text",
    "A freeform shape cannot hold text yet — its custom outline would be flattened to a \
     rectangle. Put a text box over it instead."
);

const NOT_RESTACKABLE: &str = refused!(
    "object.not-restackable",
    "Only a floating object can be brought forward or sent back; an object in the line \
     of text stacks with the text around it."
);

const TOO_MANY_FLOATS: &str = refused!(
    "object.too-many-floats",
    "There are too many floating objects here to restack another."
);

const ROTATION_NOT_FINITE: &str = refused!(
    "object.rotation-not-finite",
    "A rotation has to be a number of degrees."
);

const POSITION_H_AMBIGUOUS: &str = refused!(
    "object.position-h-ambiguous",
    "A horizontal position is either an alignment or an offset, not both."
);

const POSITION_V_AMBIGUOUS: &str = refused!(
    "object.position-v-ambiguous",
    "A vertical position is either an alignment or an offset, not both."
);

const POSITION_NOT_INLINE: &str = refused!(
    "object.position-not-inline",
    "Use Wrap Text, In Line with Text, to put this object back into the text; the \
     position controls only move a floating object."
);

const POSITION_NOT_FLOATING: &str = refused!(
    "object.position-not-floating",
    "Only a floating object has a position of its own. Give this one a text wrap first."
);

const POSITION_NOT_RESTACK: &str = refused!(
    "object.position-not-restack",
    "Use Bring Forward or Send Backward to change which object is in front; the \
     position controls do not restack."
);

const PICTURE_NO_SIZE: &str = refused!(
    "object.picture-no-size",
    "This picture has no size recorded in the document, so it cannot be made floating \
     without changing how it looks."
);

pub(crate) const NOT_PLACED: &str = refused!(
    "object.not-placed",
    "This object is not laid out on a page yet, so its position and size cannot be set."
);

pub(crate) const GROUP_RESIZE_INEXACT: &str = refused!(
    "object.group-resize-inexact",
    "This group cannot be resized exactly — one of its members has no size of its own, \
     or sizes itself to its text. Resize its members individually."
);

pub(crate) const GROUP_DEGENERATE: &str = refused!(
    "object.group-degenerate",
    "This group has no measurable size on the page, so it cannot be scaled."
);

pub(crate) const FLOAT_RESIZE_INEXACT: &str = refused!(
    "object.float-resize-inexact",
    "This object's size cannot be set exactly, so the document was left as it was."
);

pub(crate) const INLINE_RESIZE_INEXACT: &str = refused!(
    "object.inline-resize-inexact",
    "This in-line object's size cannot be set exactly, so the document was left as it \
     was."
);

pub(crate) const INLINE_RESIZE_MOVED: &str = refused!(
    "object.inline-resize-moved",
    "An object in the line of text can be resized but not moved — the text decides \
     where it sits. Give it a text wrap to move it freely."
);

pub(crate) const NOT_A_PICTURE: &str = refused!(
    "object.not-a-picture",
    "Only a picture can have its image changed."
);

pub(crate) const IMAGE_UNSUPPORTED: &str = refused!(
    "object.image-unsupported",
    "That file can't be used as a picture here. Choose a PNG, JPEG, GIF, BMP, TIFF or \
     WebP image."
);

pub(crate) const IMAGE_EMPTY: &str = refused!("object.image-empty", "That image file is empty.");

pub(crate) const NOT_FLOATING_MOVE: &str = refused!(
    "object.not-floating-move",
    "Only a floating object can be moved freely. Give this one a text wrap first."
);

pub(crate) const NOT_FLOATING_WRAP: &str = refused!(
    "object.not-floating-wrap",
    "Only a floating object has text wrapping to change."
);

pub(crate) const NO_ROTATION: &str = refused!(
    "object.no-rotation",
    "This object has no rotation or flip to change."
);

pub(crate) const NO_ALT_TEXT: &str = refused!(
    "object.no-alt-text",
    "Alternative text is stored on a picture here, and this object is not one — its \
     description is not modelled yet."
);

pub(crate) const NOT_CROPPABLE: &str = refused!(
    "object.not-croppable",
    "Cropping trims a picture's source image, and this object has none."
);

pub(crate) const NOT_FILLABLE: &str = refused!(
    "object.not-fillable",
    "A fill colour belongs to a shape, and this object is not one."
);

pub(crate) const NOT_STROKEABLE: &str = refused!(
    "object.not-strokeable",
    "An outline belongs to a shape, and this object is not one."
);

pub(crate) const NO_TEXT_STORY: &str = refused!(
    "object.no-text-story",
    "This object holds no text of its own to edit."
);

pub(crate) const NOT_DELETABLE: &str = refused!(
    "object.not-deletable",
    "This object cannot be removed on its own in this document."
);

pub(crate) const CAPABILITY_UNAVAILABLE: &str = refused!(
    "object.capability-unavailable",
    "That change doesn't apply to this object."
);

pub(crate) const CHANGE_SHAPE_NOT_A_SHAPE: &str = refused!(
    "object.change-shape-not-a-shape",
    "Only a shape or a text box has an outline shape to change."
);

pub(crate) const CHANGE_SHAPE_UNKNOWN: &str = refused!(
    "object.change-shape-unknown",
    "That shape is not one this editor can draw."
);

const fn horizontal_anchor_token(anchor: HorizontalAnchor) -> &'static str {
    match anchor {
        HorizontalAnchor::Page => "page",
        HorizontalAnchor::Margin => "margin",
        HorizontalAnchor::Column => "column",
        HorizontalAnchor::Character => "character",
        HorizontalAnchor::LeftMargin => "leftMargin",
        HorizontalAnchor::RightMargin => "rightMargin",
        HorizontalAnchor::InsideMargin => "insideMargin",
        HorizontalAnchor::OutsideMargin => "outsideMargin",
    }
}

fn parse_horizontal_anchor(token: &str) -> Option<HorizontalAnchor> {
    Some(match token {
        "page" => HorizontalAnchor::Page,
        "margin" => HorizontalAnchor::Margin,
        "column" => HorizontalAnchor::Column,
        "character" => HorizontalAnchor::Character,
        "leftMargin" => HorizontalAnchor::LeftMargin,
        "rightMargin" => HorizontalAnchor::RightMargin,
        "insideMargin" => HorizontalAnchor::InsideMargin,
        "outsideMargin" => HorizontalAnchor::OutsideMargin,
        _ => return None,
    })
}

const fn vertical_anchor_token(anchor: VerticalAnchor) -> &'static str {
    match anchor {
        VerticalAnchor::Page => "page",
        VerticalAnchor::Margin => "margin",
        VerticalAnchor::Paragraph => "paragraph",
        VerticalAnchor::Line => "line",
        VerticalAnchor::TopMargin => "topMargin",
        VerticalAnchor::BottomMargin => "bottomMargin",
        VerticalAnchor::InsideMargin => "insideMargin",
        VerticalAnchor::OutsideMargin => "outsideMargin",
    }
}

fn parse_vertical_anchor(token: &str) -> Option<VerticalAnchor> {
    Some(match token {
        "page" => VerticalAnchor::Page,
        "margin" => VerticalAnchor::Margin,
        "paragraph" => VerticalAnchor::Paragraph,
        "line" => VerticalAnchor::Line,
        "topMargin" => VerticalAnchor::TopMargin,
        "bottomMargin" => VerticalAnchor::BottomMargin,
        "insideMargin" => VerticalAnchor::InsideMargin,
        "outsideMargin" => VerticalAnchor::OutsideMargin,
        _ => return None,
    })
}

const fn horizontal_align_token(align: HorizontalAlign) -> &'static str {
    match align {
        HorizontalAlign::Left => "left",
        HorizontalAlign::Center => "center",
        HorizontalAlign::Right => "right",
        HorizontalAlign::Inside => "inside",
        HorizontalAlign::Outside => "outside",
    }
}

fn parse_horizontal_align(token: &str) -> Option<HorizontalAlign> {
    Some(match token {
        "left" => HorizontalAlign::Left,
        "center" => HorizontalAlign::Center,
        "right" => HorizontalAlign::Right,
        "inside" => HorizontalAlign::Inside,
        "outside" => HorizontalAlign::Outside,
        _ => return None,
    })
}

const fn vertical_align_token(align: VerticalAlign) -> &'static str {
    match align {
        VerticalAlign::Top => "top",
        VerticalAlign::Center => "center",
        VerticalAlign::Bottom => "bottom",
        VerticalAlign::Inside => "inside",
        VerticalAlign::Outside => "outside",
    }
}

fn parse_vertical_align(token: &str) -> Option<VerticalAlign> {
    Some(match token {
        "top" => VerticalAlign::Top,
        "center" => VerticalAlign::Center,
        "bottom" => VerticalAlign::Bottom,
        "inside" => VerticalAlign::Inside,
        "outside" => VerticalAlign::Outside,
        _ => return None,
    })
}

const fn wrap_token(wrap: WrapMode) -> &'static str {
    match wrap {
        WrapMode::Square => "square",
        WrapMode::Tight => "tight",
        WrapMode::Through => "through",
        WrapMode::TopAndBottom => "topAndBottom",
        WrapMode::None => "none",
    }
}

fn parse_wrap(token: &str) -> Option<WrapMode> {
    Some(match token {
        "square" => WrapMode::Square,
        "tight" => WrapMode::Tight,
        "through" => WrapMode::Through,
        "topAndBottom" => WrapMode::TopAndBottom,
        "none" => WrapMode::None,
        _ => return None,
    })
}

fn apply_host_wrap(anchor: &mut DrawingAnchor, token: &str) -> Result<(), String> {
    match token {
        "behind" => {
            anchor.wrap = WrapMode::None;
            anchor.behind_doc = true;
        }
        "front" => {
            anchor.wrap = WrapMode::None;
            anchor.behind_doc = false;
        }
        other => {
            anchor.wrap = parse_wrap(other)
                .filter(|wrap| *wrap != WrapMode::None)
                .ok_or_else(|| format!("unknown wrap mode: {other}"))?;
        }
    }
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AxisRead {
    relative_from: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    align: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset_emu: Option<f64>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DistancesJson {
    top_emu: f64,
    bottom_emu: f64,
    start_emu: f64,
    end_emu: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PositionRead {
    floating: bool,
    #[serde(skip_serializing_if = "core::ops::Not::not")]
    group_child: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    horizontal: Option<AxisRead>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vertical: Option<AxisRead>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wrap: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    behind_doc: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wrap_distances: Option<DistancesJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    z_order: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    allow_overlap: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    move_with_text: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AxisWrite {
    relative_from: Option<String>,
    align: Option<String>,
    offset_emu: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PositionWrite {
    floating: Option<bool>,
    horizontal: Option<AxisWrite>,
    vertical: Option<AxisWrite>,
    wrap: Option<String>,
    behind_doc: Option<bool>,
    wrap_distances: Option<DistancesJson>,
    z_order: Option<u32>,
    allow_overlap: Option<bool>,
    move_with_text: Option<bool>,
}

fn read_horizontal(axis: AnchorHorizontal) -> AxisRead {
    let (align, offset) = match axis.position {
        HorizontalPosition::Align(align) => (Some(horizontal_align_token(align)), None),
        #[allow(clippy::cast_precision_loss)]
        HorizontalPosition::Offset(emu) => (None, Some(emu as f64)),
    };
    AxisRead {
        relative_from: horizontal_anchor_token(axis.relative_from),
        align,
        offset_emu: offset,
    }
}

fn read_vertical(axis: AnchorVertical) -> AxisRead {
    let (align, offset) = match axis.position {
        VerticalPosition::Align(align) => (Some(vertical_align_token(align)), None),
        #[allow(clippy::cast_precision_loss)]
        VerticalPosition::Offset(emu) => (None, Some(emu as f64)),
    };
    AxisRead {
        relative_from: vertical_anchor_token(axis.relative_from),
        align,
        offset_emu: offset,
    }
}

fn offset_emu(value: f64, label: &str) -> Result<i64, String> {
    if !value.is_finite() {
        return Err(format!("{label} is not a finite number"));
    }
    let rounded = value.round();
    #[allow(clippy::cast_precision_loss)]
    if rounded.abs() > MAX_EMU as f64 {
        return Err(format!("{label} is outside the representable EMU range"));
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok(rounded as i64)
}

fn distance_emu(value: f64, label: &str) -> Result<i64, String> {
    let emu = offset_emu(value, label)?;
    if emu < 0 {
        return Err(format!("{label} cannot be negative"));
    }
    Ok(emu)
}

fn apply_horizontal(
    current: AnchorHorizontal,
    want: &AxisWrite,
) -> Result<AnchorHorizontal, String> {
    let relative_from = match want.relative_from.as_deref() {
        Some(token) => parse_horizontal_anchor(token)
            .ok_or_else(|| format!("unknown horizontal reference {token:?}"))?,
        None => current.relative_from,
    };
    let position = match (want.align.as_deref(), want.offset_emu) {
        (Some(_), Some(_)) => {
            return Err(POSITION_H_AMBIGUOUS.to_owned());
        }
        (Some(token), None) => HorizontalPosition::Align(
            parse_horizontal_align(token)
                .ok_or_else(|| format!("unknown horizontal alignment {token:?}"))?,
        ),
        (None, Some(value)) => {
            HorizontalPosition::Offset(offset_emu(value, "the horizontal offset")?)
        }
        (None, None) => current.position,
    };
    Ok(AnchorHorizontal {
        relative_from,
        position,
    })
}

fn apply_vertical(current: AnchorVertical, want: &AxisWrite) -> Result<AnchorVertical, String> {
    let relative_from = match want.relative_from.as_deref() {
        Some(token) => parse_vertical_anchor(token)
            .ok_or_else(|| format!("unknown vertical reference {token:?}"))?,
        None => current.relative_from,
    };
    let position = match (want.align.as_deref(), want.offset_emu) {
        (Some(_), Some(_)) => {
            return Err(POSITION_V_AMBIGUOUS.to_owned());
        }
        (Some(token), None) => VerticalPosition::Align(
            parse_vertical_align(token)
                .ok_or_else(|| format!("unknown vertical alignment {token:?}"))?,
        ),
        (None, Some(value)) => VerticalPosition::Offset(offset_emu(value, "the vertical offset")?),
        (None, None) => current.position,
    };
    Ok(AnchorVertical {
        relative_from,
        position,
    })
}

fn top_level_anchor(inlines: &[InlineNode], object: NodeId) -> Option<Option<DrawingAnchor>> {
    for inline in inlines {
        match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => return Some(None),
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                return Some(Some(drawing.anchor.clone()));
            }
            InlineNode::TextBox(text_box) if text_box.id == object => {
                return Some(text_box.anchor.clone());
            }
            InlineNode::Group(group) if group.id == object => return Some(group.anchor.clone()),
            InlineNode::EmbeddedObject(embedded)
                if embedded.id == object && embedded.anchor.is_some() =>
            {
                return Some(embedded.anchor.clone());
            }
            other => {
                if let Some(nested) = crate::docs::wasm::contained_inlines(other)
                    && let Some(found) = top_level_anchor(nested, object)
                {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn top_level_z(inlines: &[InlineNode], object: NodeId) -> Option<u32> {
    for inline in inlines {
        match inline {
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                return drawing.relative_height;
            }
            InlineNode::TextBox(text_box) if text_box.id == object => {
                return text_box.relative_height;
            }
            InlineNode::Group(group) if group.id == object => return group.relative_height,
            InlineNode::EmbeddedObject(embedded) if embedded.id == object => {
                return embedded.relative_height;
            }
            other => {
                if let Some(nested) = crate::docs::wasm::contained_inlines(other)
                    && let Some(found) = top_level_z(nested, object)
                {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn with_top_level<R>(
    inlines: &mut [InlineNode],
    object: NodeId,
    edit: &mut impl FnMut(&mut InlineNode) -> R,
) -> Option<R> {
    for inline in inlines.iter_mut() {
        let matched = match inline {
            InlineNode::Drawing(drawing) => drawing.id == object,
            InlineNode::AnchoredDrawing(drawing) => drawing.id == object,
            InlineNode::TextBox(text_box) => text_box.id == object,
            InlineNode::Group(group) => group.id == object,
            _ => false,
        };
        if matched {
            return Some(edit(inline));
        }
        if let Some(nested) = crate::docs::wasm::contained_inlines_mut(inline)
            && let Some(result) = with_top_level(nested, object, edit)
        {
            return Some(result);
        }
    }
    None
}

const fn top_level_object_id(inline: &InlineNode) -> Option<NodeId> {
    match inline {
        InlineNode::Drawing(drawing) => Some(drawing.id),
        InlineNode::AnchoredDrawing(drawing) => Some(drawing.id),
        InlineNode::TextBox(text_box) => Some(text_box.id),
        InlineNode::Group(group) => Some(group.id),
        _ => None,
    }
}

fn default_float_anchor() -> DrawingAnchor {
    DrawingAnchor {
        horizontal: AnchorHorizontal {
            relative_from: HorizontalAnchor::Column,
            position: HorizontalPosition::Offset(0),
        },
        vertical: AnchorVertical {
            relative_from: VerticalAnchor::Paragraph,
            position: VerticalPosition::Offset(0),
        },
        wrap: WrapMode::Square,
        wrap_text: None,
        wrap_distances: WrapDistances::default(),
        behind_doc: false,
        wrap_polygon: None,
        allow_overlap: true,
    }
}

struct Member {
    inline: InlineNode,
    left_emu: i64,
    top_emu: i64,
    width_emu: i64,
    height_emu: i64,
}

fn into_group_child(inline: InlineNode, offset: PointEmu, extent: Extent) -> Option<GroupChild> {
    Some(match inline {
        InlineNode::AnchoredDrawing(drawing) => {
            let drawing = *drawing;
            GroupChild::Picture(GroupPicture {
                id: drawing.id,
                media: drawing.media,
                offset,
                extent: drawing.extent,
                descr: drawing.descr,
                crop: drawing.crop,
                opacity: drawing.opacity,
                hyperlink: drawing.hyperlink,
                border: drawing.border,
                flip_h: drawing.flip_h,
                flip_v: drawing.flip_v,
                rotation: drawing.rotation,
            })
        }
        InlineNode::TextBox(text_box) => {
            let text_box = *text_box;
            GroupChild::TextBox(GroupTextBox {
                id: text_box.id,
                offset,
                extent: text_box.extent.unwrap_or(extent),
                geometry: ShapeGeometry::Rectangle,
                preset: None,
                adjustments: Vec::new(),
                blocks: text_box.blocks,
                fill: text_box.fill,
                border: text_box.border,
                body_properties: text_box.body_properties,
                hyperlink: text_box.hyperlink,
                flip_h: false,
                flip_v: false,
                rotation: None,
                shadow: None,
            })
        }
        InlineNode::Group(group) => {
            let mut group = *group;
            group.anchor = None;
            group.relative_height = None;
            group.transform.offset = offset;
            group.transform.extent = group.extent;
            GroupChild::Group(Box::new(group))
        }
        _ => return None,
    })
}

fn out_of_group_child(
    child: GroupChild,
    anchor: DrawingAnchor,
    relative_height: Option<u32>,
    group_id: impl FnOnce() -> Result<NodeId, String>,
) -> Result<InlineNode, String> {
    Ok(match child {
        GroupChild::Picture(picture) => InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
            id: picture.id,
            media: picture.media,
            extent: picture.extent,
            anchor,
            descr: picture.descr,
            relative_height,
            crop: picture.crop,
            opacity: picture.opacity,
            hyperlink: picture.hyperlink,
            border: picture.border,
            flip_h: picture.flip_h,
            flip_v: picture.flip_v,
            rotation: picture.rotation,
        })),
        GroupChild::TextBox(text_box)
            if !text_box.flip_h && !text_box.flip_v && text_box.rotation.is_none() =>
        {
            InlineNode::TextBox(Box::new(TextBox {
                hyperlink: text_box.hyperlink,
                id: text_box.id,
                anchor: Some(anchor),
                relative_height,
                extent: Some(text_box.extent),
                fill: text_box.fill,
                border: text_box.border,
                body_properties: text_box.body_properties,
                blocks: text_box.blocks,
                shadow: None,
            }))
        }
        GroupChild::Group(nested) => {
            let mut group = *nested;
            group.anchor = Some(anchor);
            group.relative_height = relative_height;
            group.extent = group.transform.extent;
            InlineNode::Group(Box::new(group))
        }
        other => {
            let extent = group_child_extent(&other);
            let mut child = other;
            set_group_child_offset(&mut child, PointEmu { x_emu: 0, y_emu: 0 });
            InlineNode::Group(Box::new(WordprocessingGroup {
                id: group_id()?,
                anchor: Some(anchor),
                relative_height,
                extent,
                transform: GroupTransform {
                    offset: PointEmu { x_emu: 0, y_emu: 0 },
                    extent,
                    child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                    child_extent: extent,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                },
                hyperlink: None,
                children: vec![child],
            }))
        }
    })
}

const fn group_child_extent(child: &GroupChild) -> Extent {
    match child {
        GroupChild::Picture(picture) => picture.extent,
        GroupChild::TextBox(text_box) => text_box.extent,
        GroupChild::Shape(shape) => shape.extent,
        GroupChild::Group(group) => group.transform.extent,
    }
}

fn set_group_child_offset(child: &mut GroupChild, offset: PointEmu) {
    match child {
        GroupChild::Picture(picture) => picture.offset = offset,
        GroupChild::TextBox(text_box) => text_box.offset = offset,
        GroupChild::Shape(shape) => shape.offset = offset,
        GroupChild::Group(group) => group.transform.offset = offset,
    }
}

fn round_emu(value: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    {
        (value.round() as i64).clamp(-MAX_EMU, MAX_EMU)
    }
}

fn parent_space_scale(transform: &GroupTransform) -> (f64, f64) {
    let axis = |parent: i64, child: i64| {
        if child > 0 && parent > 0 {
            #[allow(clippy::cast_precision_loss)]
            {
                parent as f64 / child as f64
            }
        } else {
            1.0
        }
    };
    (
        axis(transform.extent.width_emu, transform.child_extent.width_emu),
        axis(
            transform.extent.height_emu,
            transform.child_extent.height_emu,
        ),
    )
}

fn child_page_origin(child: &GroupChild, placed: &[(NodeId, i64, i64)]) -> Option<(i64, i64)> {
    fn leaf(id: NodeId, placed: &[(NodeId, i64, i64)]) -> Option<(i64, i64)> {
        placed
            .iter()
            .find(|(subject, _, _)| *subject == id)
            .map(|(_, left, top)| (*left, *top))
    }
    match child {
        GroupChild::Picture(picture) => leaf(picture.id, placed),
        GroupChild::TextBox(text_box) => leaf(text_box.id, placed),
        GroupChild::Shape(shape) => leaf(shape.id, placed),
        GroupChild::Group(nested) => {
            let mut corner: Option<(i64, i64)> = None;
            for inner in &nested.children {
                let found = child_page_origin(inner, placed)?;
                corner =
                    Some(corner.map_or(found, |(left, top)| (left.min(found.0), top.min(found.1))));
            }
            corner
        }
    }
}

fn scaled_group_child(mut child: GroupChild, (sx, sy): (f64, f64)) -> GroupChild {
    if (sx - 1.0).abs() < f64::EPSILON && (sy - 1.0).abs() < f64::EPSILON {
        return child;
    }
    let scale = |extent: Extent| Extent {
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        width_emu: ((extent.width_emu as f64 * sx).round() as i64).clamp(0, MAX_EMU),
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        height_emu: ((extent.height_emu as f64 * sy).round() as i64).clamp(0, MAX_EMU),
    };
    match &mut child {
        GroupChild::Picture(picture) => picture.extent = scale(picture.extent),
        GroupChild::TextBox(text_box) => text_box.extent = scale(text_box.extent),
        GroupChild::Shape(shape) => shape.extent = scale(shape.extent),
        GroupChild::Group(nested) => {
            nested.transform.extent = scale(nested.transform.extent);
            nested.extent = nested.transform.extent;
        }
    }
    child
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = objectPosition)]
    #[must_use]
    pub fn object_position(&self, node: &str) -> String {
        let Ok(object) = node.parse::<NodeId>() else {
            return String::new();
        };
        let Some(paragraph) = self.paragraph_of_object(object) else {
            return if self.paragraph_containing_inline_deep(object).is_some() {
                serde_json::to_string(&PositionRead {
                    floating: false,
                    group_child: true,
                    horizontal: None,
                    vertical: None,
                    wrap: None,
                    behind_doc: None,
                    wrap_distances: None,
                    z_order: None,
                    allow_overlap: None,
                    move_with_text: None,
                })
                .unwrap_or_default()
            } else {
                String::new()
            };
        };
        let Some(source) = find_paragraph_any(&self.document, paragraph) else {
            return String::new();
        };
        let Some(anchor) = top_level_anchor(&source.inlines, object) else {
            return String::new();
        };
        let read = match anchor {
            None => PositionRead {
                floating: false,
                group_child: false,
                horizontal: None,
                vertical: None,
                wrap: None,
                behind_doc: None,
                wrap_distances: None,
                z_order: None,
                allow_overlap: None,
                move_with_text: None,
            },
            #[allow(clippy::cast_precision_loss)]
            Some(anchor) => PositionRead {
                floating: true,
                group_child: false,
                horizontal: Some(read_horizontal(anchor.horizontal)),
                vertical: Some(read_vertical(anchor.vertical)),
                wrap: Some(wrap_token(anchor.wrap)),
                behind_doc: Some(anchor.behind_doc),
                wrap_distances: Some(DistancesJson {
                    top_emu: anchor.wrap_distances.top_emu as f64,
                    bottom_emu: anchor.wrap_distances.bottom_emu as f64,
                    start_emu: anchor.wrap_distances.start_emu as f64,
                    end_emu: anchor.wrap_distances.end_emu as f64,
                }),
                z_order: top_level_z(&source.inlines, object),
                allow_overlap: Some(anchor.allow_overlap),
                move_with_text: Some(moves_with_text(anchor.vertical.relative_from)),
            },
        };
        serde_json::to_string(&read).unwrap_or_default()
    }

    #[wasm_bindgen(js_name = setObjectPosition)]
    pub fn set_object_position(
        &mut self,
        node: &str,
        position: &str,
    ) -> Result<EditResult, JsValue> {
        self.set_object_position_inner(node, position)
            .map_err(to_js)
    }

    fn set_object_position_inner(
        &mut self,
        node: &str,
        position: &str,
    ) -> Result<EditResult, String> {
        let object = node
            .parse::<NodeId>()
            .map_err(|_| "invalid node id".to_owned())?;
        let want: PositionWrite =
            serde_json::from_str(position).map_err(|error| format!("bad position: {error}"))?;
        let paragraph = self
            .paragraph_of_object(object)
            .ok_or_else(|| NOT_AN_OBJECT.to_owned())?;
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| NOT_AN_OBJECT.to_owned())?;
        let found =
            top_level_anchor(&source.inlines, object).ok_or_else(|| NOT_AN_OBJECT.to_owned())?;
        if want.floating == Some(false) {
            return Err(POSITION_NOT_INLINE.to_owned());
        }
        let mut anchor = found.ok_or_else(|| POSITION_NOT_FLOATING.to_owned())?;
        if let Some(z) = want.z_order
            && top_level_z(&source.inlines, object) != Some(z)
        {
            return Err(POSITION_NOT_RESTACK.to_owned());
        }
        if let Some(axis) = want.horizontal.as_ref() {
            anchor.horizontal = apply_horizontal(anchor.horizontal, axis)?;
        }
        if let Some(axis) = want.vertical.as_ref() {
            anchor.vertical = apply_vertical(anchor.vertical, axis)?;
        }
        if let Some(token) = want.wrap.as_deref() {
            anchor.wrap =
                parse_wrap(token).ok_or_else(|| format!("unknown wrap mode {token:?}"))?;
        }
        if let Some(behind) = want.behind_doc {
            anchor.behind_doc = behind;
        }
        if let Some(distances) = want.wrap_distances.as_ref() {
            anchor.wrap_distances = WrapDistances {
                top_emu: distance_emu(distances.top_emu, "the top wrap distance")?,
                bottom_emu: distance_emu(distances.bottom_emu, "the bottom wrap distance")?,
                start_emu: distance_emu(distances.start_emu, "the leading wrap distance")?,
                end_emu: distance_emu(distances.end_emu, "the trailing wrap distance")?,
            };
        }
        if let Some(allow) = want.allow_overlap {
            anchor.allow_overlap = allow;
        }
        if let Some(moves) = want.move_with_text {
            if want
                .vertical
                .as_ref()
                .is_some_and(|axis| axis.relative_from.is_some())
            {
                return Err(MOVE_WITH_TEXT_AMBIGUOUS.to_owned());
            }
            anchor.vertical =
                self.move_with_text_vertical(object, paragraph, anchor.vertical, moves)?;
        }
        self.apply_action_caret_as(
            vec![Operation::SetAnchor {
                object,
                anchor: Box::new(anchor),
            }],
            Pos::new(object, 0),
            HistoryKind::ObjectMove,
        )
    }

    #[wasm_bindgen(js_name = setObjectAnchorKind)]
    pub fn set_object_anchor_kind(
        &mut self,
        node: &str,
        kind: &str,
        wrap: Option<String>,
    ) -> Result<EditResult, JsValue> {
        self.set_object_anchor_kind_with(node, kind, wrap.as_deref())
            .map_err(to_js)
    }

    fn set_object_anchor_kind_with(
        &mut self,
        node: &str,
        kind: &str,
        wrap: Option<&str>,
    ) -> Result<EditResult, String> {
        let floating = match kind {
            "inline" => false,
            "floating" => true,
            other => return Err(format!("unknown anchor kind {other:?}")),
        };
        let mut float_anchor = default_float_anchor();
        if let Some(wrap) = wrap {
            apply_host_wrap(&mut float_anchor, wrap)?;
        }
        let object = node
            .parse::<NodeId>()
            .map_err(|_| "invalid node id".to_owned())?;
        let paragraph = self
            .paragraph_of_object(object)
            .ok_or_else(|| NOT_AN_OBJECT.to_owned())?;
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| NOT_AN_OBJECT.to_owned())?;
        let mut inlines = source.inlines.clone();
        let z = if floating { self.next_float_z() } else { 0 };
        let changed = with_top_level(&mut inlines, object, &mut |inline| {
            convert_anchor_kind(inline, floating, z, &float_anchor)
        })
        .ok_or_else(|| NOT_AN_OBJECT.to_owned())??;
        if !changed {
            return Ok(self.finish_edit(Pos::new(object, 0)));
        }
        self.apply_action_caret_as(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            Pos::new(object, 0),
            HistoryKind::ObjectMove,
        )
    }

    #[wasm_bindgen(js_name = canGroupObjects)]
    #[must_use]
    pub fn can_group_objects(&self, nodes: &str) -> String {
        match self.group_members(nodes) {
            Ok(_) => "{\"can\":true}".to_owned(),
            Err(reason) => serde_json::json!({"can": false, "reason": reason}).to_string(),
        }
    }

    #[wasm_bindgen(js_name = groupObjects)]
    pub fn group_objects(&mut self, nodes: &str) -> Result<EditResult, JsValue> {
        self.group_objects_inner(nodes).map_err(to_js)
    }

    fn group_objects_inner(&mut self, nodes: &str) -> Result<EditResult, String> {
        let (paragraph, ids) = self.group_members(nodes)?;
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| NOT_AN_OBJECT.to_owned())?;
        let mut inlines = source.inlines.clone();

        let boxes: Vec<_> = self
            .object_boxes()
            .into_iter()
            .filter(|placed| ids.contains(&placed.root))
            .collect();
        if boxes.len() != ids.len() {
            return Err(GROUP_UNPLACED.to_owned());
        }

        let anchors: Vec<Option<DrawingAnchor>> = ids
            .iter()
            .map(|id| top_level_anchor(&inlines, *id).flatten())
            .collect();
        let zs: Vec<Option<u32>> = ids.iter().map(|id| top_level_z(&inlines, *id)).collect();
        let mut first_index = usize::MAX;
        let mut members: Vec<Member> = Vec::with_capacity(ids.len());
        let mut index = 0;
        inlines.retain(|inline| {
            let taken = top_level_object_id(inline).filter(|id| ids.contains(id));
            if let Some(id) = taken {
                let placed = boxes
                    .iter()
                    .find(|placed| placed.root == id)
                    .expect("collected above");
                first_index = first_index.min(index);
                members.push(Member {
                    inline: inline.clone(),
                    left_emu: i64::from(placed.rect.origin.x.raw()) * EMU_PER_TWIP_I64,
                    top_emu: i64::from(placed.rect.origin.y.raw()) * EMU_PER_TWIP_I64,
                    width_emu: i64::from(placed.rect.size.width.raw()) * EMU_PER_TWIP_I64,
                    height_emu: i64::from(placed.rect.size.height.raw()) * EMU_PER_TWIP_I64,
                });
            }
            index += 1;
            taken.is_none()
        });
        if members.len() != ids.len() {
            return Err(GROUP_NOT_SIBLING.to_owned());
        }

        let left = members.iter().map(|m| m.left_emu).min().unwrap_or(0);
        let top = members.iter().map(|m| m.top_emu).min().unwrap_or(0);
        let right = members
            .iter()
            .map(|m| m.left_emu.saturating_add(m.width_emu))
            .max()
            .unwrap_or(0);
        let bottom = members
            .iter()
            .map(|m| m.top_emu.saturating_add(m.height_emu))
            .max()
            .unwrap_or(0);
        let extent = Extent {
            width_emu: (right - left).max(1),
            height_emu: (bottom - top).max(1),
        };

        let anchor = anchor_at_page(
            anchors
                .into_iter()
                .flatten()
                .next()
                .unwrap_or_else(default_float_anchor),
            left,
            top,
        );
        let relative_height = zs.into_iter().flatten().max();

        let mut children = Vec::with_capacity(members.len());
        for member in members {
            let offset = match &member.inline {
                InlineNode::Group(group) => {
                    let bounds = crate::docs::wasm::group_content_bounds(group, group.transform)
                        .ok_or_else(|| GROUP_UNBOUNDED.to_owned())?;
                    PointEmu {
                        x_emu: group.transform.offset.x_emu + member.left_emu
                            - round_emu(bounds.left)
                            - left,
                        y_emu: group.transform.offset.y_emu + member.top_emu
                            - round_emu(bounds.top)
                            - top,
                    }
                }
                _ => PointEmu {
                    x_emu: member.left_emu - left,
                    y_emu: member.top_emu - top,
                },
            };
            let child_extent = Extent {
                width_emu: member.width_emu.max(1),
                height_emu: member.height_emu.max(1),
            };
            children.push(
                into_group_child(member.inline, offset, child_extent)
                    .ok_or_else(|| GROUP_INLINE.to_owned())?,
            );
        }

        let group = WordprocessingGroup {
            id: self
                .edit_ids
                .next_id()
                .map_err(|_| "id space exhausted".to_owned())?,
            anchor: Some(anchor),
            relative_height,
            extent,
            transform: GroupTransform {
                offset: PointEmu { x_emu: 0, y_emu: 0 },
                extent,
                child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                child_extent: extent,
                flip_h: false,
                flip_v: false,
                rotation: None,
            },
            hyperlink: None,
            children,
        };
        let group_id = group.id;
        let at = first_index.min(inlines.len());
        inlines.insert(at, InlineNode::Group(Box::new(group)));

        self.apply_action_caret_as(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            Pos::new(group_id, 0),
            HistoryKind::ObjectMove,
        )
    }

    #[wasm_bindgen(js_name = ungroupObject)]
    pub fn ungroup_object(&mut self, node: &str) -> Result<EditResult, JsValue> {
        self.ungroup_object_inner(node).map_err(to_js)
    }

    fn ungroup_object_inner(&mut self, node: &str) -> Result<EditResult, String> {
        let object = node
            .parse::<NodeId>()
            .map_err(|_| "invalid node id".to_owned())?;
        let paragraph = self
            .paragraph_of_object(object)
            .ok_or_else(|| NOT_A_GROUP.to_owned())?;

        let placed: Vec<(NodeId, i64, i64)> = self
            .object_boxes_including_group_children()
            .into_iter()
            .map(|entry| {
                (
                    entry.subject,
                    i64::from(entry.rect.origin.x.raw()) * EMU_PER_TWIP_I64,
                    i64::from(entry.rect.origin.y.raw()) * EMU_PER_TWIP_I64,
                )
            })
            .collect();

        let source =
            find_paragraph_any(&self.document, paragraph).ok_or_else(|| NOT_A_GROUP.to_owned())?;
        let mut inlines = source.inlines.clone();

        let at = inlines
            .iter()
            .position(|inline| matches!(inline, InlineNode::Group(group) if group.id == object))
            .ok_or_else(|| {
                if crate::docs::wasm::object_group_any_surface(&self.document, object).is_some() {
                    GROUP_IN_WRAPPER.to_owned()
                } else {
                    NOT_A_GROUP.to_owned()
                }
            })?;
        let InlineNode::Group(group) = inlines.remove(at) else {
            unreachable!("matched immediately above");
        };
        let group = *group;
        let anchor = group
            .anchor
            .clone()
            .ok_or_else(|| GROUP_NOT_FLOATING.to_owned())?;
        if group.children.is_empty() {
            return Err(GROUP_EMPTY.to_owned());
        }
        let scale = parent_space_scale(&group.transform);
        let relative_height = group.relative_height;

        let mut replacements = Vec::with_capacity(group.children.len());
        for child in group.children {
            let (left, top) = child_page_origin(&child, &placed)
                .ok_or_else(|| GROUP_PARTLY_UNPLACED.to_owned())?;
            let child = match child {
                GroupChild::Group(nested) => {
                    let bounds = crate::docs::wasm::group_content_bounds(&nested, nested.transform)
                        .ok_or_else(|| GROUP_UNBOUNDED.to_owned())?;
                    let inset = PointEmu {
                        x_emu: -round_emu(
                            (bounds.left - nested.transform.offset.x_emu as f64) * scale.0,
                        ),
                        y_emu: -round_emu(
                            (bounds.top - nested.transform.offset.y_emu as f64) * scale.1,
                        ),
                    };
                    let mut nested = scaled_group_child(GroupChild::Group(nested), scale);
                    set_group_child_offset(&mut nested, inset);
                    nested
                }
                leaf => scaled_group_child(leaf, scale),
            };
            let ids = &mut self.edit_ids;
            replacements.push(out_of_group_child(
                child,
                anchor_at_page(anchor.clone(), left, top),
                relative_height,
                || ids.next_id().map_err(|_| "id space exhausted".to_owned()),
            )?);
        }

        let first = replacements
            .first()
            .and_then(top_level_object_id)
            .unwrap_or(object);
        for (index, inline) in replacements.into_iter().enumerate() {
            let at = (at + index).min(inlines.len());
            inlines.insert(at, inline);
        }

        self.apply_action_caret_as(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            Pos::new(first, 0),
            HistoryKind::ObjectMove,
        )
    }

    #[wasm_bindgen(js_name = setObjectZOrder)]
    pub fn set_object_z_order(&mut self, node: &str, order: &str) -> Result<EditResult, JsValue> {
        self.set_object_z_order_inner(node, order).map_err(to_js)
    }

    fn set_object_z_order_inner(&mut self, node: &str, order: &str) -> Result<EditResult, String> {
        let step = ZStep::parse(order).ok_or_else(|| format!("unknown z-order {order:?}"))?;
        let object = node
            .parse::<NodeId>()
            .map_err(|_| "invalid node id".to_owned())?;
        if let Some(result) = self.restack_group_child(object, step)? {
            return Ok(result);
        }
        self.restack_float(object, step)
    }

    #[wasm_bindgen(js_name = addTextToShape)]
    pub fn add_text_to_shape(&mut self, node: &str) -> Result<EditResult, JsValue> {
        self.add_text_to_shape_inner(node).map_err(to_js)
    }

    fn add_text_to_shape_inner(&mut self, node: &str) -> Result<EditResult, String> {
        let object = node
            .parse::<NodeId>()
            .map_err(|_| "invalid node id".to_owned())?;
        let paragraph = self
            .paragraph_containing_inline_deep(object)
            .ok_or_else(|| NOT_A_GROUP_CHILD.to_owned())?;
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| NOT_A_GROUP_CHILD.to_owned())?;
        let mut inlines = source.inlines.clone();
        let body = self
            .edit_ids
            .next_id()
            .map_err(|_| "id space exhausted".to_owned())?;
        match add_text_in_inlines(&mut inlines, object, body)? {
            AddText::Added => {}
            AddText::Already(existing) => return Ok(self.finish_edit(Pos::new(existing, 0))),
            AddText::NotAShape => return Err(NOT_A_GROUP_CHILD.to_owned()),
        }
        self.apply_action_caret_as(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            Pos::new(body, 0),
            HistoryKind::ObjectInsert,
        )
    }

    #[wasm_bindgen(js_name = changeShape)]
    pub fn change_shape(&mut self, node: &str, geometry: &str) -> Result<EditResult, JsValue> {
        self.change_shape_inner(node, geometry).map_err(to_js)
    }

    pub(crate) fn change_shape_inner(
        &mut self,
        node: &str,
        geometry: &str,
    ) -> Result<EditResult, String> {
        let object = node
            .parse::<NodeId>()
            .map_err(|_| "invalid node id".to_owned())?;
        let geometry = match geometry {
            "rectangle" => ShapeGeometry::Rectangle,
            "roundRectangle" => ShapeGeometry::RoundRectangle,
            "rightTriangle" => ShapeGeometry::RightTriangle,
            token => ShapeGeometry::from_preset_token(token)
                .ok_or_else(|| CHANGE_SHAPE_UNKNOWN.to_owned())?,
        };
        let paragraph = self
            .paragraph_containing_inline_deep(object)
            .ok_or_else(|| CHANGE_SHAPE_NOT_A_SHAPE.to_owned())?;
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| CHANGE_SHAPE_NOT_A_SHAPE.to_owned())?;
        let mut inlines = source.inlines.clone();
        if !change_shape_in_inlines(&mut inlines, object, geometry) {
            return Err(CHANGE_SHAPE_NOT_A_SHAPE.to_owned());
        }
        self.apply_action_caret_as(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            Pos::new(object, 0),
            HistoryKind::Formatting,
        )
    }

    #[wasm_bindgen(js_name = objectTransform)]
    #[must_use]
    pub fn object_transform(&self, node: &str) -> String {
        let Ok(object) = node.parse::<NodeId>() else {
            return String::new();
        };
        let mut found = None;
        crate::docs::wasm::visit_paragraphs_all_surfaces(&self.document, &mut |paragraph| {
            if found.is_none() {
                found = read_transform_in_inlines(&paragraph.inlines, object);
            }
        });
        let Some((rotation, flip_h, flip_v)) = found else {
            return String::new();
        };
        serde_json::json!({
            "rotationDegrees": rotation.map(|sixty_thousandths| {
                f64::from(sixty_thousandths) / 60_000.0
            }),
            "flipH": flip_h,
            "flipV": flip_v,
        })
        .to_string()
    }

    #[wasm_bindgen(js_name = setObjectRotation)]
    pub fn set_object_rotation(
        &mut self,
        node: &str,
        degrees: Option<f64>,
    ) -> Result<EditResult, JsValue> {
        self.set_object_rotation_inner(node, degrees).map_err(to_js)
    }

    fn set_object_rotation_inner(
        &mut self,
        node: &str,
        degrees: Option<f64>,
    ) -> Result<EditResult, String> {
        let rotation = match degrees {
            None => None,
            Some(value) => {
                if !value.is_finite() {
                    return Err(ROTATION_NOT_FINITE.to_owned());
                }
                let normalised = value.rem_euclid(360.0) * 60_000.0;
                #[allow(clippy::cast_possible_truncation)]
                Some(normalised.round() as i32)
            }
        };
        self.edit_transform(node, TransformEdit::Rotation(rotation))
    }

    #[wasm_bindgen(js_name = setObjectFlip)]
    pub fn set_object_flip(
        &mut self,
        node: &str,
        flip_h: bool,
        flip_v: bool,
    ) -> Result<EditResult, JsValue> {
        self.edit_transform(node, TransformEdit::Flip { flip_h, flip_v })
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteGroupMember)]
    pub fn delete_group_member(&mut self, node: &str) -> Result<EditResult, JsValue> {
        self.delete_group_member_inner(node).map_err(to_js)
    }

    pub(crate) fn delete_group_member_inner(&mut self, node: &str) -> Result<EditResult, String> {
        let object = node
            .parse::<NodeId>()
            .map_err(|_| "invalid node id".to_owned())?;
        let reference = crate::docs::wasm::body_group_object_ref(self.document.body(), object)
            .filter(|reference| reference.root != object)
            .ok_or_else(|| NOT_A_GROUP_CHILD.to_owned())?;
        if reference.leaf_count <= 1 {
            return self.apply_action(vec![Operation::DeleteObject {
                object: reference.root,
            }]);
        }
        let paragraph = self
            .paragraph_of_object(reference.root)
            .ok_or_else(|| NOT_A_GROUP_CHILD.to_owned())?;
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| NOT_A_GROUP_CHILD.to_owned())?;
        let mut inlines = source.inlines.clone();
        let removed = with_top_level(&mut inlines, reference.root, &mut |inline| match inline {
            InlineNode::Group(group) => remove_group_member(&mut group.children, object),
            _ => false,
        });
        if removed != Some(true) {
            return Err(NOT_A_GROUP_CHILD.to_owned());
        }
        self.apply_action_caret_as(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            Pos::new(reference.root, 0),
            HistoryKind::ObjectDelete,
        )
    }

    #[wasm_bindgen(js_name = replacePicture)]
    pub fn replace_picture(
        &mut self,
        node: &str,
        bytes: Vec<u8>,
        width_emu: f64,
        height_emu: f64,
        mime: String,
    ) -> Result<EditResult, JsValue> {
        self.replace_picture_inner(node, bytes, width_emu, height_emu, &mime)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = pictureNaturalSize)]
    #[must_use]
    pub fn picture_natural_size(&self, node: &str) -> Vec<f64> {
        self.picture_natural_size_emu(node)
            .map(|(width, height)| vec![width as f64, height as f64])
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = pictureBytes)]
    #[must_use]
    pub fn picture_bytes(&self, node: &str) -> Option<Vec<u8>> {
        self.picture_resource(node).map(|(_, bytes)| bytes.to_vec())
    }

    #[wasm_bindgen(js_name = pictureMediaType)]
    #[must_use]
    pub fn picture_media_type(&self, node: &str) -> Option<String> {
        self.picture_resource(node)
            .map(|(media_type, _)| media_type.to_owned())
    }
}

impl WasmDocument {
    fn picture_resource(&self, node: &str) -> Option<(&str, &[u8])> {
        let object = node.parse::<NodeId>().ok()?;
        let media = crate::docs::edit::standalone_picture_media(&self.document, object)?;
        let reference = self.document.definitions().media.get(&media)?;
        let bytes = self.resources.get(&reference.part_name)?;
        Some((reference.media_type.as_str(), bytes))
    }

    pub(crate) fn picture_natural_size_emu(&self, node: &str) -> Option<(i64, i64)> {
        use crate::docs::command::objects::{pixel_size, pixels_to_emu};
        let (media_type, bytes) = self.picture_resource(node)?;
        let (width, height) = pixel_size(media_type, bytes)?;
        Some((pixels_to_emu(width), pixels_to_emu(height)))
    }

    pub(crate) fn replace_picture_inner(
        &mut self,
        node: &str,
        bytes: Vec<u8>,
        width_emu: f64,
        height_emu: f64,
        mime: &str,
    ) -> Result<EditResult, String> {
        use crate::docs::model::v1::{MediaId, MediaReference};
        let object = node
            .parse::<NodeId>()
            .map_err(|_| "invalid node id".to_owned())?;
        let (media_type, ext) =
            crate::docs::wasm::image_part_type(mime).ok_or_else(|| IMAGE_UNSUPPORTED.to_owned())?;
        if bytes.is_empty() {
            return Err(IMAGE_EMPTY.to_owned());
        }
        let natural = Extent {
            width_emu: crate::docs::wasm::bounded_emu_reason(width_emu, 1, MAX_EMU, "width")?,
            height_emu: crate::docs::wasm::bounded_emu_reason(height_emu, 1, MAX_EMU, "height")?,
        };
        let paragraph = self
            .paragraph_of_object(object)
            .or_else(|| self.paragraph_containing_inline_deep(object))
            .ok_or_else(|| NOT_A_PICTURE.to_owned())?;
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| NOT_A_PICTURE.to_owned())?;
        let mut inlines = source.inlines.clone();
        let media_seq = self
            .edit_ids
            .next_id()
            .map_err(|_| "id space exhausted".to_owned())?;
        let media = MediaId::new(media_seq);
        if !replace_picture_in_inlines(&mut inlines, object, media, natural) {
            return Err(NOT_A_PICTURE.to_owned());
        }
        let part_name = format!("word/media/editor-{media_seq}.{ext}");
        self.resources.insert(part_name.clone(), bytes);
        let reference = MediaReference {
            relationship_id: format!("rIdEditorImg{media_seq}"),
            media_type: media_type.to_owned(),
            part_name,
        };
        self.apply_action_caret_as(
            vec![
                Operation::SetMediaReference {
                    id: media,
                    reference: Some(Box::new(reference)),
                },
                Operation::SetInlines {
                    node: paragraph,
                    inlines,
                },
            ],
            Pos::new(object, 0),
            HistoryKind::ObjectInsert,
        )
    }
}

fn remove_group_member(children: &mut Vec<GroupChild>, object: NodeId) -> bool {
    let id = |child: &GroupChild| match child {
        GroupChild::Picture(picture) => picture.id,
        GroupChild::TextBox(text_box) => text_box.id,
        GroupChild::Shape(shape) => shape.id,
        GroupChild::Group(group) => group.id,
    };
    if let Some(at) = children.iter().position(|child| id(child) == object) {
        children.remove(at);
        return true;
    }
    let found = children.iter_mut().any(|child| match child {
        GroupChild::Group(nested) => remove_group_member(&mut nested.children, object),
        GroupChild::Picture(_) | GroupChild::TextBox(_) | GroupChild::Shape(_) => false,
    });
    if found {
        children.retain(
            |child| !matches!(child, GroupChild::Group(group) if group.children.is_empty()),
        );
    }
    found
}

fn fit_within(natural: Extent, frame: Option<Extent>) -> Extent {
    let Some(frame) = frame.filter(|f| f.width_emu > 0 && f.height_emu > 0) else {
        return natural;
    };
    #[allow(clippy::cast_precision_loss)]
    let scale = (frame.width_emu as f64 / natural.width_emu as f64)
        .min(frame.height_emu as f64 / natural.height_emu as f64);
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    let scaled = |value: i64| ((value as f64 * scale).round() as i64).clamp(1, MAX_EMU);
    Extent {
        width_emu: scaled(natural.width_emu),
        height_emu: scaled(natural.height_emu),
    }
}

fn replace_picture_in_inlines(
    inlines: &mut [InlineNode],
    object: NodeId,
    media: crate::docs::model::v1::MediaId,
    natural: Extent,
) -> bool {
    for inline in inlines.iter_mut() {
        match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => {
                drawing.extent = Some(fit_within(natural, drawing.extent));
                drawing.media = media;
                drawing.crop = None;
                return true;
            }
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                drawing.extent = fit_within(natural, Some(drawing.extent));
                drawing.media = media;
                drawing.crop = None;
                return true;
            }
            InlineNode::Group(group) => {
                if replace_picture_in_group(&mut group.children, object, media, natural) {
                    return true;
                }
            }
            other => {
                if let Some(nested) = crate::docs::wasm::contained_inlines_mut(other)
                    && replace_picture_in_inlines(nested, object, media, natural)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn replace_picture_in_group(
    children: &mut [GroupChild],
    object: NodeId,
    media: crate::docs::model::v1::MediaId,
    natural: Extent,
) -> bool {
    for child in children.iter_mut() {
        match child {
            GroupChild::Picture(picture) if picture.id == object => {
                picture.extent = fit_within(natural, Some(picture.extent));
                picture.media = media;
                picture.crop = None;
                return true;
            }
            GroupChild::Group(nested) => {
                if replace_picture_in_group(&mut nested.children, object, media, natural) {
                    return true;
                }
            }
            GroupChild::Picture(_) | GroupChild::TextBox(_) | GroupChild::Shape(_) => {}
        }
    }
    false
}

struct Float {
    id: NodeId,
    paragraph: NodeId,
    z: u32,
    behind_doc: bool,
}

impl WasmDocument {
    fn paragraph_of_object(&self, object: NodeId) -> Option<NodeId> {
        let mut found = None;
        crate::docs::wasm::visit_paragraphs_all_surfaces(&self.document, &mut |paragraph| {
            if found.is_none() && top_level_anchor(&paragraph.inlines, object).is_some() {
                found = Some(paragraph.id);
            }
        });
        found
    }

    fn group_members(&self, nodes: &str) -> Result<(NodeId, Vec<NodeId>), String> {
        let names: Vec<String> = serde_json::from_str(nodes)
            .map_err(|_| "expected a JSON array of node ids".to_owned())?;
        let mut ids: Vec<NodeId> = Vec::with_capacity(names.len());
        for name in &names {
            let id = name
                .parse::<NodeId>()
                .map_err(|_| format!("invalid node id {name:?}"))?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.len() < 2 {
            return Err(GROUP_TOO_FEW.to_owned());
        }

        let mut paragraph = None;
        for id in &ids {
            let owner = self
                .paragraph_of_object(*id)
                .ok_or_else(|| GROUP_MEMBER_MISSING.to_owned())?;
            match paragraph {
                None => paragraph = Some(owner),
                Some(first) if first == owner => {}
                Some(_) => {
                    return Err(GROUP_NOT_SIBLING.to_owned());
                }
            }
        }
        let paragraph = paragraph.expect("at least two ids");
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| GROUP_MEMBER_MISSING.to_owned())?;

        for id in &ids {
            if !source
                .inlines
                .iter()
                .any(|inline| top_level_object_id(inline) == Some(*id))
            {
                return Err(GROUP_IN_WRAPPER.to_owned());
            }
            match top_level_anchor(&source.inlines, *id) {
                Some(Some(_)) => {}
                Some(None) => {
                    return Err(GROUP_INLINE.to_owned());
                }
                None => return Err(GROUP_MEMBER_MISSING.to_owned()),
            }
        }

        let mut page = None;
        let mut placed = 0;
        for object in self.object_boxes() {
            if !ids.contains(&object.root) {
                continue;
            }
            placed += 1;
            match page {
                None => page = Some(object.page),
                Some(first) if first == object.page => {}
                Some(_) => {
                    return Err(GROUP_ACROSS_PAGES.to_owned());
                }
            }
        }
        if placed != ids.len() {
            return Err(GROUP_UNPLACED.to_owned());
        }
        Ok((paragraph, ids))
    }

    fn restack_group_child(
        &mut self,
        object: NodeId,
        step: ZStep,
    ) -> Result<Option<EditResult>, String> {
        let Some(paragraph) = self.paragraph_containing_inline_deep(object) else {
            return Ok(None);
        };
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| NOT_AN_OBJECT.to_owned())?;
        let mut inlines = source.inlines.clone();
        if !restack_child_in_inlines(&mut inlines, object, step) {
            return Ok(None);
        }
        self.apply_action_caret_as(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            Pos::new(object, 0),
            HistoryKind::ObjectMove,
        )
        .map(Some)
    }

    pub(crate) fn next_float_z(&self) -> u32 {
        let mut floats: Vec<Float> = Vec::new();
        crate::docs::wasm::visit_paragraphs_all_surfaces(&self.document, &mut |paragraph| {
            collect_floats(&paragraph.inlines, paragraph.id, &mut floats);
        });
        floats
            .iter()
            .map(|float| float.z)
            .max()
            .map_or(1, |z| z.saturating_add(1))
    }

    fn restack_float(&mut self, object: NodeId, step: ZStep) -> Result<EditResult, String> {
        let mut floats: Vec<Float> = Vec::new();
        crate::docs::wasm::visit_paragraphs_all_surfaces(&self.document, &mut |paragraph| {
            collect_floats(&paragraph.inlines, paragraph.id, &mut floats);
        });
        let Some(position) = floats.iter().position(|float| float.id == object) else {
            return Err(NOT_RESTACKABLE.to_owned());
        };
        let band = floats[position].behind_doc;

        let mut order: Vec<usize> = (0..floats.len())
            .filter(|i| floats[*i].behind_doc == band)
            .collect();
        order.sort_by_key(|i| (floats[*i].z, *i));
        let Some(at) = order.iter().position(|i| *i == position) else {
            return Err(NOT_RESTACKABLE.to_owned());
        };
        let last = order.len() - 1;
        let target = match step {
            ZStep::Front => last,
            ZStep::Back => 0,
            ZStep::Forward => (at + 1).min(last),
            ZStep::Backward => at.saturating_sub(1),
        };
        if target == at {
            return Ok(self.finish_edit(Pos::new(object, 0)));
        }
        let moved = order.remove(at);
        order.insert(target, moved);

        let mut wanted: Vec<(NodeId, NodeId, u32)> = Vec::new();
        for (rank, index) in order.into_iter().enumerate() {
            let float = &floats[index];
            let rank = u32::try_from(rank).map_err(|_| TOO_MANY_FLOATS.to_owned())?;
            if float.z != rank {
                wanted.push((float.paragraph, float.id, rank));
            }
        }
        if wanted.is_empty() {
            return Ok(self.finish_edit(Pos::new(object, 0)));
        }

        let mut paragraphs: Vec<NodeId> = Vec::new();
        for (paragraph, _, _) in &wanted {
            if !paragraphs.contains(paragraph) {
                paragraphs.push(*paragraph);
            }
        }
        let mut operations = Vec::with_capacity(paragraphs.len());
        for paragraph in paragraphs {
            let source = find_paragraph_any(&self.document, paragraph)
                .ok_or_else(|| NOT_AN_OBJECT.to_owned())?;
            let mut inlines = source.inlines.clone();
            for (owner, id, rank) in &wanted {
                if *owner == paragraph {
                    set_float_z(&mut inlines, *id, *rank);
                }
            }
            operations.push(Operation::SetInlines {
                node: paragraph,
                inlines,
            });
        }
        self.apply_action_caret_as(operations, Pos::new(object, 0), HistoryKind::ObjectMove)
    }

    fn edit_transform(&mut self, node: &str, edit: TransformEdit) -> Result<EditResult, String> {
        let object = node
            .parse::<NodeId>()
            .map_err(|_| "invalid node id".to_owned())?;
        let paragraph = self
            .paragraph_of_object(object)
            .or_else(|| self.paragraph_containing_inline_deep(object))
            .ok_or_else(|| NOT_AN_OBJECT.to_owned())?;
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| NOT_AN_OBJECT.to_owned())?;
        let mut inlines = source.inlines.clone();
        let kind = match edit {
            TransformEdit::Rotation(_) => HistoryKind::ObjectRotate,
            TransformEdit::Flip { .. } => HistoryKind::ObjectFlip,
        };
        if !edit_transform_in_inlines(&mut inlines, object, edit) {
            return Err(NO_ROTATION.to_owned());
        }
        self.apply_action_caret_as(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            Pos::new(object, 0),
            kind,
        )
    }
}

fn moves_with_text(reference: VerticalAnchor) -> bool {
    matches!(reference, VerticalAnchor::Paragraph | VerticalAnchor::Line)
}

impl WasmDocument {
    fn move_with_text_vertical(
        &self,
        object: NodeId,
        paragraph: NodeId,
        current: AnchorVertical,
        moves: bool,
    ) -> Result<AnchorVertical, String> {
        if moves_with_text(current.relative_from) == moves {
            return Ok(current);
        }
        let paragraph_top_emu =
            crate::docs::layout::anchor::paragraph_anchor_box(self.painted_layout(), paragraph)
                .map(|(_, rect)| i64::from(rect.origin.y.raw()) * EMU_PER_TWIP_I64);
        let old_reference_top = match current.relative_from {
            VerticalAnchor::Page => Some(0),
            VerticalAnchor::Paragraph | VerticalAnchor::Line => paragraph_top_emu,
            _ => None,
        };
        let top_emu = match (current.position, old_reference_top) {
            (VerticalPosition::Offset(offset), Some(reference)) => reference + offset,
            _ => {
                let top = self
                    .object_boxes()
                    .into_iter()
                    .filter(|candidate| candidate.root == object)
                    .map(|candidate| candidate.rect.origin.y.raw())
                    .min()
                    .ok_or_else(|| MOVE_WITH_TEXT_UNPLACED.to_owned())?;
                i64::from(top) * EMU_PER_TWIP_I64
            }
        };
        let (relative_from, reference_top) = if moves {
            (
                VerticalAnchor::Paragraph,
                paragraph_top_emu.ok_or_else(|| MOVE_WITH_TEXT_UNPLACED.to_owned())?,
            )
        } else {
            (VerticalAnchor::Page, 0)
        };
        Ok(AnchorVertical {
            relative_from,
            position: VerticalPosition::Offset((top_emu - reference_top).clamp(-MAX_EMU, MAX_EMU)),
        })
    }
}

pub(crate) const MOVE_WITH_TEXT_AMBIGUOUS: &str =
    "moveWithText and a vertical relativeFrom cannot be set together";

pub(crate) const MOVE_WITH_TEXT_UNPLACED: &str =
    "the object is not laid out on a body page, so Move with text cannot keep it in place";

fn collect_floats(inlines: &[InlineNode], paragraph: NodeId, out: &mut Vec<Float>) {
    for inline in inlines {
        match inline {
            InlineNode::AnchoredDrawing(drawing) => out.push(Float {
                id: drawing.id,
                paragraph,
                z: drawing.relative_height.unwrap_or(0),
                behind_doc: drawing.anchor.behind_doc,
            }),
            InlineNode::TextBox(text_box) => {
                if let Some(anchor) = text_box.anchor.as_ref() {
                    out.push(Float {
                        id: text_box.id,
                        paragraph,
                        z: text_box.relative_height.unwrap_or(0),
                        behind_doc: anchor.behind_doc,
                    });
                }
            }
            InlineNode::Group(group) => {
                if let Some(anchor) = group.anchor.as_ref() {
                    out.push(Float {
                        id: group.id,
                        paragraph,
                        z: group.relative_height.unwrap_or(0),
                        behind_doc: anchor.behind_doc,
                    });
                }
            }
            other => {
                if let Some(nested) = crate::docs::wasm::contained_inlines(other) {
                    collect_floats(nested, paragraph, out);
                }
            }
        }
    }
}

fn set_float_z(inlines: &mut [InlineNode], object: NodeId, z: u32) -> bool {
    with_top_level(inlines, object, &mut |inline| match inline {
        InlineNode::AnchoredDrawing(drawing) => {
            drawing.relative_height = Some(z);
            true
        }
        InlineNode::TextBox(text_box) => {
            text_box.relative_height = Some(z);
            true
        }
        InlineNode::Group(group) => {
            group.relative_height = Some(z);
            true
        }
        _ => false,
    })
    .unwrap_or(false)
}

fn restack_child_in_inlines(inlines: &mut [InlineNode], object: NodeId, step: ZStep) -> bool {
    for inline in inlines.iter_mut() {
        match inline {
            InlineNode::Group(group) => {
                if restack_child_in_group(group, object, step) {
                    return true;
                }
            }
            other => {
                if let Some(nested) = crate::docs::wasm::contained_inlines_mut(other)
                    && restack_child_in_inlines(nested, object, step)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn restack_child_in_group(group: &mut WordprocessingGroup, object: NodeId, step: ZStep) -> bool {
    if let Some(at) = group.children.iter().position(|child| match child {
        GroupChild::Picture(picture) => picture.id == object,
        GroupChild::TextBox(text_box) => text_box.id == object,
        GroupChild::Shape(shape) => shape.id == object,
        GroupChild::Group(nested) => nested.id == object,
    }) {
        let last = group.children.len() - 1;
        let target = match step {
            ZStep::Front => last,
            ZStep::Back => 0,
            ZStep::Forward => (at + 1).min(last),
            ZStep::Backward => at.saturating_sub(1),
        };
        if target != at {
            let child = group.children.remove(at);
            group.children.insert(target, child);
        }
        return true;
    }
    for child in &mut group.children {
        if let GroupChild::Group(nested) = child
            && restack_child_in_group(nested, object, step)
        {
            return true;
        }
    }
    false
}

enum AddText {
    Added,
    Already(NodeId),
    NotAShape,
}

fn change_shape_in_inlines(
    inlines: &mut [InlineNode],
    object: NodeId,
    geometry: ShapeGeometry,
) -> bool {
    fn in_children(children: &mut [GroupChild], object: NodeId, geometry: ShapeGeometry) -> bool {
        for child in children.iter_mut() {
            match child {
                GroupChild::Shape(shape) if shape.id == object => {
                    shape.geometry = geometry;
                    shape.preset = None;
                    shape.adjustments.clear();
                    shape.path = None;
                    return true;
                }
                GroupChild::TextBox(text_box) if text_box.id == object => {
                    text_box.geometry = geometry;
                    text_box.preset = None;
                    text_box.adjustments.clear();
                    return true;
                }
                GroupChild::Group(nested) => {
                    if in_children(&mut nested.children, object, geometry) {
                        return true;
                    }
                }
                GroupChild::Shape(_) | GroupChild::TextBox(_) | GroupChild::Picture(_) => {}
            }
        }
        false
    }
    for inline in inlines.iter_mut() {
        let found = match inline {
            InlineNode::Group(group) => in_children(&mut group.children, object, geometry),
            other => crate::docs::wasm::contained_inlines_mut(other)
                .is_some_and(|nested| change_shape_in_inlines(nested, object, geometry)),
        };
        if found {
            return true;
        }
    }
    false
}

fn add_text_in_inlines(
    inlines: &mut [InlineNode],
    object: NodeId,
    body: NodeId,
) -> Result<AddText, String> {
    for inline in inlines.iter_mut() {
        let found = match inline {
            InlineNode::Group(group) => add_text_in_group(group, object, body)?,
            other => match crate::docs::wasm::contained_inlines_mut(other) {
                Some(nested) => add_text_in_inlines(nested, object, body)?,
                None => AddText::NotAShape,
            },
        };
        if !matches!(found, AddText::NotAShape) {
            return Ok(found);
        }
    }
    Ok(AddText::NotAShape)
}

fn add_text_in_group(
    group: &mut WordprocessingGroup,
    object: NodeId,
    body: NodeId,
) -> Result<AddText, String> {
    for child in &mut group.children {
        match child {
            GroupChild::TextBox(text_box) if text_box.id == object => {
                let first = text_box.blocks.iter().find_map(|block| match block {
                    BlockNode::Paragraph(paragraph) => Some(paragraph.id),
                    _ => None,
                });
                return Ok(first.map_or(AddText::NotAShape, AddText::Already));
            }
            GroupChild::Shape(shape) if shape.id == object => {
                if shape.path.is_some() {
                    return Err(FREEFORM_NO_TEXT.to_owned());
                }
                *child = GroupChild::TextBox(GroupTextBox {
                    id: shape.id,
                    offset: shape.offset,
                    extent: shape.extent,
                    geometry: shape.geometry,
                    preset: shape.preset.clone(),
                    adjustments: shape.adjustments.clone(),
                    blocks: vec![BlockNode::Paragraph(Paragraph {
                        id: body,
                        properties: ParagraphProperties::default().into(),
                        inlines: Vec::new(),
                    })],
                    fill: shape.fill.clone(),
                    border: shape.stroke,
                    body_properties: TextBoxBodyProperties::default(),
                    hyperlink: shape.hyperlink.clone(),
                    flip_h: shape.flip_h,
                    flip_v: shape.flip_v,
                    rotation: shape.rotation,
                    shadow: None,
                });
                return Ok(AddText::Added);
            }
            GroupChild::Group(nested) => {
                let found = add_text_in_group(nested, object, body)?;
                if !matches!(found, AddText::NotAShape) {
                    return Ok(found);
                }
            }
            _ => {}
        }
    }
    Ok(AddText::NotAShape)
}

#[derive(Clone, Copy, Debug)]
enum TransformEdit {
    Rotation(Option<i32>),
    Flip { flip_h: bool, flip_v: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ZStep {
    Front,
    Back,
    Forward,
    Backward,
}

impl ZStep {
    fn parse(token: &str) -> Option<Self> {
        Some(match token {
            "front" => Self::Front,
            "back" => Self::Back,
            "forward" => Self::Forward,
            "backward" => Self::Backward,
            _ => return None,
        })
    }
}

fn anchor_at_page(mut anchor: DrawingAnchor, left_emu: i64, top_emu: i64) -> DrawingAnchor {
    anchor.horizontal = AnchorHorizontal {
        relative_from: HorizontalAnchor::Page,
        position: HorizontalPosition::Offset(left_emu.clamp(-MAX_EMU, MAX_EMU)),
    };
    anchor.vertical = AnchorVertical {
        relative_from: VerticalAnchor::Page,
        position: VerticalPosition::Offset(top_emu.clamp(-MAX_EMU, MAX_EMU)),
    };
    anchor
}

fn convert_anchor_kind(
    inline: &mut InlineNode,
    floating: bool,
    z: u32,
    float_anchor: &DrawingAnchor,
) -> Result<bool, String> {
    match inline {
        InlineNode::Drawing(drawing) if floating => {
            let extent = drawing.extent.ok_or_else(|| PICTURE_NO_SIZE.to_owned())?;
            let drawing = drawing.as_ref().clone();
            *inline = InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
                id: drawing.id,
                media: drawing.media,
                extent,
                anchor: float_anchor.clone(),
                descr: drawing.descr,
                relative_height: Some(z),
                crop: drawing.crop,
                opacity: drawing.opacity,
                hyperlink: drawing.hyperlink,
                border: drawing.border,
                flip_h: drawing.flip_h,
                flip_v: drawing.flip_v,
                rotation: drawing.rotation,
            }));
            Ok(true)
        }
        InlineNode::AnchoredDrawing(drawing) if !floating => {
            let drawing = drawing.as_ref().clone();
            *inline = InlineNode::Drawing(Box::new(crate::docs::model::v1::Drawing {
                id: drawing.id,
                media: drawing.media,
                extent: Some(drawing.extent),
                descr: drawing.descr,
                crop: drawing.crop,
                opacity: drawing.opacity,
                hyperlink: drawing.hyperlink,
                border: drawing.border,
                flip_h: drawing.flip_h,
                flip_v: drawing.flip_v,
                rotation: drawing.rotation,
            }));
            Ok(true)
        }
        InlineNode::TextBox(text_box) => {
            let had = text_box.anchor.is_some();
            if had == floating {
                return Ok(false);
            }
            text_box.anchor = floating.then(|| float_anchor.clone());
            text_box.relative_height = floating.then_some(z);
            Ok(true)
        }
        InlineNode::Group(group) => {
            let had = group.anchor.is_some();
            if had == floating {
                return Ok(false);
            }
            group.anchor = floating.then(|| float_anchor.clone());
            group.relative_height = floating.then_some(z);
            Ok(true)
        }
        InlineNode::Drawing(_) | InlineNode::AnchoredDrawing(_) => Ok(false),
        _ => Err(NOT_AN_OBJECT.to_owned()),
    }
}

fn read_transform_in_inlines(
    inlines: &[InlineNode],
    object: NodeId,
) -> Option<(Option<i32>, bool, bool)> {
    for inline in inlines {
        match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => {
                return Some((drawing.rotation, drawing.flip_h, drawing.flip_v));
            }
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                return Some((drawing.rotation, drawing.flip_h, drawing.flip_v));
            }
            InlineNode::Group(group) => {
                if group.id == object {
                    return Some((
                        group.transform.rotation,
                        group.transform.flip_h,
                        group.transform.flip_v,
                    ));
                }
                if let Some(found) = read_transform_in_group(group, object) {
                    return Some(found);
                }
            }
            InlineNode::TextBox(text_box) => {
                if let Some(found) = read_transform_in_blocks(&text_box.blocks, object) {
                    return Some(found);
                }
            }
            other => {
                if let Some(nested) = crate::docs::wasm::contained_inlines(other)
                    && let Some(found) = read_transform_in_inlines(nested, object)
                {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn read_transform_in_group(
    group: &WordprocessingGroup,
    object: NodeId,
) -> Option<(Option<i32>, bool, bool)> {
    for child in &group.children {
        match child {
            GroupChild::Picture(picture) if picture.id == object => {
                return Some((picture.rotation, picture.flip_h, picture.flip_v));
            }
            GroupChild::TextBox(text_box) if text_box.id == object => {
                return Some((text_box.rotation, text_box.flip_h, text_box.flip_v));
            }
            GroupChild::Shape(shape) if shape.id == object => {
                return Some((shape.rotation, shape.flip_h, shape.flip_v));
            }
            GroupChild::TextBox(text_box) => {
                if let Some(found) = read_transform_in_blocks(&text_box.blocks, object) {
                    return Some(found);
                }
            }
            GroupChild::Group(nested) => {
                if nested.id == object {
                    return Some((
                        nested.transform.rotation,
                        nested.transform.flip_h,
                        nested.transform.flip_v,
                    ));
                }
                if let Some(found) = read_transform_in_group(nested, object) {
                    return Some(found);
                }
            }
            GroupChild::Picture(_) | GroupChild::Shape(_) => {}
        }
    }
    None
}

fn read_transform_in_blocks(
    blocks: &[crate::docs::model::v1::BlockNode],
    object: NodeId,
) -> Option<(Option<i32>, bool, bool)> {
    use crate::docs::model::v1::BlockNode;
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(found) = read_transform_in_inlines(&paragraph.inlines, object) {
                    return Some(found);
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(found) = read_transform_in_blocks(&cell.blocks, object) {
                            return Some(found);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(found) = read_transform_in_blocks(&sdt.blocks, object) {
                    return Some(found);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn edit_transform_in_inlines(
    inlines: &mut [InlineNode],
    object: NodeId,
    edit: TransformEdit,
) -> bool {
    for inline in inlines.iter_mut() {
        match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => {
                apply_transform(
                    edit,
                    &mut drawing.rotation,
                    &mut drawing.flip_h,
                    &mut drawing.flip_v,
                );
                return true;
            }
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                apply_transform(
                    edit,
                    &mut drawing.rotation,
                    &mut drawing.flip_h,
                    &mut drawing.flip_v,
                );
                return true;
            }
            InlineNode::Group(group) => {
                if group.id == object {
                    let transform = &mut group.transform;
                    apply_transform(
                        edit,
                        &mut transform.rotation,
                        &mut transform.flip_h,
                        &mut transform.flip_v,
                    );
                    return true;
                }
                if edit_transform_in_group(group, object, edit) {
                    return true;
                }
            }
            InlineNode::TextBox(text_box) => {
                if edit_transform_in_blocks(&mut text_box.blocks, object, edit) {
                    return true;
                }
            }
            other => {
                if let Some(nested) = crate::docs::wasm::contained_inlines_mut(other)
                    && edit_transform_in_inlines(nested, object, edit)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn edit_transform_in_group(
    group: &mut WordprocessingGroup,
    object: NodeId,
    edit: TransformEdit,
) -> bool {
    for child in &mut group.children {
        match child {
            GroupChild::Picture(picture) if picture.id == object => {
                apply_transform(
                    edit,
                    &mut picture.rotation,
                    &mut picture.flip_h,
                    &mut picture.flip_v,
                );
                return true;
            }
            GroupChild::Shape(shape) if shape.id == object => {
                apply_transform(
                    edit,
                    &mut shape.rotation,
                    &mut shape.flip_h,
                    &mut shape.flip_v,
                );
                return true;
            }
            GroupChild::TextBox(text_box) => {
                if text_box.id == object {
                    apply_transform(
                        edit,
                        &mut text_box.rotation,
                        &mut text_box.flip_h,
                        &mut text_box.flip_v,
                    );
                    return true;
                }
                if edit_transform_in_blocks(&mut text_box.blocks, object, edit) {
                    return true;
                }
            }
            GroupChild::Group(nested) => {
                if nested.id == object {
                    let transform = &mut nested.transform;
                    apply_transform(
                        edit,
                        &mut transform.rotation,
                        &mut transform.flip_h,
                        &mut transform.flip_v,
                    );
                    return true;
                }
                if edit_transform_in_group(nested, object, edit) {
                    return true;
                }
            }
            GroupChild::Picture(_) | GroupChild::Shape(_) => {}
        }
    }
    false
}

fn edit_transform_in_blocks(
    blocks: &mut [crate::docs::model::v1::BlockNode],
    object: NodeId,
    edit: TransformEdit,
) -> bool {
    use crate::docs::model::v1::BlockNode;
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if edit_transform_in_inlines(&mut paragraph.inlines, object, edit) {
                    return true;
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if edit_transform_in_blocks(&mut cell.blocks, object, edit) {
                            return true;
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if edit_transform_in_blocks(&mut sdt.blocks, object, edit) {
                    return true;
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    false
}

fn apply_transform(
    edit: TransformEdit,
    rotation: &mut Option<i32>,
    flip_h: &mut bool,
    flip_v: &mut bool,
) {
    match edit {
        TransformEdit::Rotation(value) => *rotation = value,
        TransformEdit::Flip {
            flip_h: h,
            flip_v: v,
        } => {
            *flip_h = h;
            *flip_v = v;
        }
    }
}
