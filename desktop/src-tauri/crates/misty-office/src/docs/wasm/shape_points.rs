// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::{Operation, find_shape, visit_paragraphs_all_surfaces};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    CustomGeometry, GeometryPoint, GeometryProgram, GeometryRect, GeometryValue, GroupChild,
    GroupShape, InlineDescent, InlineDescentMut, InlineNode, PathFill, ResolvedCommand,
    ResolvedGeometry, ShapeGeometry, ShapePath, ShapePathCommand, inline_descent,
    inline_descent_mut, preset_shape,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{EditResult, HistoryKind, WasmDocument, node_id_msg, to_js};

const MAX_PATHS: usize = 64;
const MAX_COMMANDS: usize = 4096;

const MAX_OVERSHOOT: f64 = 4.0;

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct EditPoints {
    pub width_emu: i64,
    pub height_emu: i64,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    #[serde(default)]
    pub rotation: i32,
    pub paths: Vec<EditPath>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct EditPath {
    #[serde(default)]
    pub fill: PathFill,
    #[serde(default = "yes")]
    pub stroke: bool,
    pub commands: Vec<EditCommand>,
}

const fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct EditCommand {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = shapeEditPoints)]
    pub fn shape_edit_points(&self, shape: &str) -> Result<String, JsValue> {
        self.shape_edit_points_inner(shape)
            .and_then(|points| serde_json::to_string(&points).map_err(|e| e.to_string()))
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = setShapeEditPoints)]
    pub fn set_shape_edit_points(
        &mut self,
        shape: &str,
        points_json: &str,
    ) -> Result<EditResult, JsValue> {
        self.set_shape_edit_points_inner(shape, points_json)
            .map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn shape_edit_points_inner(&self, shape: &str) -> Result<EditPoints, String> {
        let id = node_id_msg(shape)?;
        let shape = find_shape(&self.document, id).ok_or_else(not_a_shape)?;
        let (width, height) = box_of(shape);
        let resolved = evaluate(shape, width, height).ok_or_else(unavailable)?;
        Ok(EditPoints {
            width_emu: shape.extent.width_emu,
            height_emu: shape.extent.height_emu,
            flip_h: shape.flip_h,
            flip_v: shape.flip_v,
            rotation: shape.rotation.unwrap_or(0),
            paths: resolved
                .paths
                .iter()
                .map(|path| EditPath {
                    fill: path.fill,
                    stroke: path.stroke,
                    commands: path.commands.iter().map(edit_command).collect(),
                })
                .collect(),
        })
    }

    pub(crate) fn set_shape_edit_points_inner(
        &mut self,
        shape: &str,
        points_json: &str,
    ) -> Result<EditResult, String> {
        let id = node_id_msg(shape)?;
        let points: EditPoints = serde_json::from_str(points_json).map_err(|_| invalid())?;
        let current = find_shape(&self.document, id).ok_or_else(not_a_shape)?;
        let (width, height) = box_of(current);
        let text_rect = evaluate(current, width, height).map(|resolved| {
            let r = resolved.text_rect;
            GeometryRect {
                left: literal(r.left),
                top: literal(r.top),
                right: literal(r.right),
                bottom: literal(r.bottom),
            }
        });
        let geometry = custom_geometry(&points, width, height, current.extent.width_emu)?
            .with_text_rect(text_rect);
        geometry.check(&[]).map_err(|_| invalid())?;

        let (paragraph, mut inlines) =
            paragraph_holding(&self.document, id).ok_or_else(not_a_shape)?;
        let target = shape_in_inlines_mut(&mut inlines, id).ok_or_else(not_a_shape)?;
        target.geometry = ShapeGeometry::Other;
        target.preset = None;
        target.adjustments.clear();
        target.path = Some(geometry);
        self.apply_action_as(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            HistoryKind::Formatting,
        )
    }
}

#[allow(clippy::cast_precision_loss)]
fn box_of(shape: &GroupShape) -> (f64, f64) {
    (
        shape.extent.width_emu as f64,
        shape.extent.height_emu as f64,
    )
}

fn evaluate(shape: &GroupShape, width: f64, height: f64) -> Option<ResolvedGeometry> {
    if let Some(custom) = &shape.path {
        return GeometryProgram::compile(&shape.adjustments, custom)
            .ok()?
            .evaluate(width, height, &[]);
    }
    let token = shape.geometry.preset_token().or(shape.preset.as_deref())?;
    preset_shape(token)?
        .program()
        .evaluate(width, height, &shape.adjustments)
}

fn edit_command(command: &ResolvedCommand) -> EditCommand {
    let at = |p: &crate::docs::model::v1::ResolvedPoint| [p.x, p.y];
    let (kind, points) = match command {
        ResolvedCommand::MoveTo(p) => ("moveTo", vec![at(p)]),
        ResolvedCommand::LineTo(p) => ("lineTo", vec![at(p)]),
        ResolvedCommand::QuadTo { control, point } => ("quadTo", vec![at(control), at(point)]),
        ResolvedCommand::CubicTo {
            control1,
            control2,
            point,
        } => ("cubicTo", vec![at(control1), at(control2), at(point)]),
        ResolvedCommand::Close => ("close", Vec::new()),
    };
    EditCommand {
        kind: kind.to_owned(),
        points,
    }
}

fn custom_geometry(
    points: &EditPoints,
    width: f64,
    height: f64,
    width_emu: i64,
) -> Result<CustomGeometry, String> {
    if points.paths.is_empty() || points.paths.len() > MAX_PATHS {
        return Err(invalid());
    }
    let reach = width.max(height).max(1.0) * MAX_OVERSHOOT;
    let point = |[x, y]: [f64; 2]| -> Result<GeometryPoint, String> {
        if !(x.is_finite() && y.is_finite()) || x.abs() > reach || y.abs() > reach {
            return Err(invalid());
        }
        #[allow(clippy::cast_possible_truncation)]
        Ok(GeometryPoint::literal(x.round() as i64, y.round() as i64))
    };
    let mut paths = Vec::with_capacity(points.paths.len());
    for path in &points.paths {
        if path.commands.is_empty() || path.commands.len() > MAX_COMMANDS {
            return Err(invalid());
        }
        if path.commands[0].kind != "moveTo" {
            return Err(invalid());
        }
        let mut commands = Vec::with_capacity(path.commands.len());
        for command in &path.commands {
            let p = &command.points;
            let built = match (command.kind.as_str(), p.len()) {
                ("moveTo", 1) => ShapePathCommand::MoveTo {
                    point: point(p[0])?,
                },
                ("lineTo", 1) => ShapePathCommand::LineTo {
                    point: point(p[0])?,
                },
                ("quadTo", 2) => ShapePathCommand::QuadBezTo {
                    control: point(p[0])?,
                    point: point(p[1])?,
                },
                ("cubicTo", 3) => ShapePathCommand::CubicBezTo {
                    control1: point(p[0])?,
                    control2: point(p[1])?,
                    point: point(p[2])?,
                },
                ("close", 0) => ShapePathCommand::Close,
                _ => return Err(invalid()),
            };
            commands.push(built);
        }
        let mut shape_path = ShapePath::new(commands);
        shape_path.width_emu = width_emu;
        #[allow(clippy::cast_possible_truncation)]
        {
            shape_path.height_emu = height.round() as i64;
        }
        shape_path.fill = path.fill;
        shape_path.stroke = path.stroke;
        paths.push(shape_path);
    }
    Ok(CustomGeometry::from_paths(paths))
}

#[allow(clippy::cast_possible_truncation)]
fn literal(value: f64) -> GeometryValue {
    GeometryValue::Literal(value.round() as i64)
}

fn paragraph_holding(
    document: &crate::docs::model::v1::Document,
    id: NodeId,
) -> Option<(NodeId, Vec<InlineNode>)> {
    let mut found = None;
    visit_paragraphs_all_surfaces(document, &mut |paragraph| {
        if found.is_none() && inlines_hold(&paragraph.inlines, id) {
            found = Some((paragraph.id, paragraph.inlines.clone()));
        }
    });
    found
}

fn inlines_hold(inlines: &[InlineNode], id: NodeId) -> bool {
    inlines.iter().any(|inline| match inline_descent(inline) {
        InlineDescent::Inlines(nested) => inlines_hold(nested, id),
        InlineDescent::Group(children) => children_hold(children, id),
        InlineDescent::Blocks(_) | InlineDescent::Leaf => false,
    })
}

fn children_hold(children: &[GroupChild], id: NodeId) -> bool {
    children.iter().any(|child| match child {
        GroupChild::Shape(shape) => shape.id == id,
        GroupChild::Group(nested) => children_hold(&nested.children, id),
        GroupChild::Picture(_) | GroupChild::TextBox(_) => false,
    })
}

fn shape_in_inlines_mut(inlines: &mut [InlineNode], id: NodeId) -> Option<&mut GroupShape> {
    for inline in inlines {
        let found = match inline_descent_mut(inline) {
            InlineDescentMut::Inlines(nested) => shape_in_inlines_mut(nested, id),
            InlineDescentMut::Group(children) => shape_in_children_mut(children, id),
            InlineDescentMut::Blocks(_) | InlineDescentMut::Leaf => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn shape_in_children_mut(children: &mut [GroupChild], id: NodeId) -> Option<&mut GroupShape> {
    for child in children {
        let found = match child {
            GroupChild::Shape(shape) if shape.id == id => Some(shape),
            GroupChild::Group(nested) => shape_in_children_mut(&mut nested.children, id),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn not_a_shape() -> String {
    crate::docs::edit::refusal::marked(
        "shape.points-not-shape",
        "Edit Points works on a shape. Select a shape first.",
    )
}

fn unavailable() -> String {
    crate::docs::edit::refusal::marked(
        "shape.points-unavailable",
        "This shape's outline can't be edited at its current size.",
    )
}

fn invalid() -> String {
    crate::docs::edit::refusal::marked(
        "shape.points-invalid",
        "These points don't make a shape outline.",
    )
}
