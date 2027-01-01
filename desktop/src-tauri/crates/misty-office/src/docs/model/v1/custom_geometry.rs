// SPDX-License-Identifier: Apache-2.0

use serde::{Deserialize, Deserializer, Serialize};

use super::{MAX_EMU, MAX_SHAPE_GUIDE_NAME_BYTES, PointEmu, ShapeAdjustment};

pub const MAX_SHAPE_PATH_COMMANDS: usize = 1024;

pub const MAX_SHAPE_PATHS: usize = 64;

pub const MAX_SHAPE_GUIDES: usize = 256;

pub const MAX_SHAPE_HANDLES: usize = 64;

pub const MAX_SHAPE_CONNECTIONS: usize = 64;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum GeometryValue {
    Literal(i64),
    Guide(String),
}

impl GeometryValue {
    #[must_use]
    pub fn parse(token: &str) -> Option<Self> {
        if let Ok(value) = token.parse::<i64>() {
            return Some(Self::Literal(value));
        }
        (!token.is_empty()
            && token.len() <= MAX_SHAPE_GUIDE_NAME_BYTES
            && !token.chars().any(char::is_whitespace))
        .then(|| Self::Guide(token.to_owned()))
    }

    #[must_use]
    pub fn literal(&self) -> Option<i64> {
        match self {
            Self::Literal(value) => Some(*value),
            Self::Guide(_) => None,
        }
    }

    #[must_use]
    pub fn token(&self) -> String {
        match self {
            Self::Literal(value) => value.to_string(),
            Self::Guide(name) => name.clone(),
        }
    }

    fn in_bounds(&self) -> bool {
        match self {
            Self::Literal(value) => (-MAX_EMU..=MAX_EMU).contains(value),
            Self::Guide(name) => !name.is_empty() && name.len() <= MAX_SHAPE_GUIDE_NAME_BYTES,
        }
    }
}

impl From<i64> for GeometryValue {
    fn from(value: i64) -> Self {
        Self::Literal(value)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GeometryPoint {
    #[serde(alias = "xEmu")]
    pub x: GeometryValue,
    #[serde(alias = "yEmu")]
    pub y: GeometryValue,
}

impl GeometryPoint {
    #[must_use]
    pub fn literal(x: i64, y: i64) -> Self {
        Self {
            x: GeometryValue::Literal(x),
            y: GeometryValue::Literal(y),
        }
    }

    #[must_use]
    pub fn as_literal(&self) -> Option<PointEmu> {
        Some(PointEmu {
            x_emu: self.x.literal()?,
            y_emu: self.y.literal()?,
        })
    }
}

impl From<PointEmu> for GeometryPoint {
    fn from(point: PointEmu) -> Self {
        Self::literal(point.x_emu, point.y_emu)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PathFill {
    #[default]
    Norm,
    None,
    Lighten,
    LightenLess,
    Darken,
    DarkenLess,
}

impl PathFill {
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Norm => "norm",
            Self::None => "none",
            Self::Lighten => "lighten",
            Self::LightenLess => "lightenLess",
            Self::Darken => "darken",
            Self::DarkenLess => "darkenLess",
        }
    }

    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        Some(match token {
            "norm" => Self::Norm,
            "none" => Self::None,
            "lighten" => Self::Lighten,
            "lightenLess" => Self::LightenLess,
            "darken" => Self::Darken,
            "darkenLess" => Self::DarkenLess,
            _ => return None,
        })
    }

    fn is_norm(&self) -> bool {
        *self == Self::Norm
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ShapePathCommand {
    MoveTo {
        point: GeometryPoint,
    },
    LineTo {
        point: GeometryPoint,
    },
    #[serde(rename_all = "camelCase")]
    ArcTo {
        width_radius: GeometryValue,
        height_radius: GeometryValue,
        start_angle: GeometryValue,
        swing_angle: GeometryValue,
    },
    CubicBezTo {
        control1: GeometryPoint,
        control2: GeometryPoint,
        point: GeometryPoint,
    },
    QuadBezTo {
        control: GeometryPoint,
        point: GeometryPoint,
    },
    Close,
}

impl ShapePathCommand {
    #[must_use]
    pub fn is_segment(&self) -> bool {
        matches!(
            self,
            Self::LineTo { .. }
                | Self::ArcTo { .. }
                | Self::CubicBezTo { .. }
                | Self::QuadBezTo { .. }
        )
    }

    pub fn points(&self) -> impl Iterator<Item = &GeometryPoint> + '_ {
        let (a, b, c) = match self {
            Self::MoveTo { point } | Self::LineTo { point } => (Some(point), None, None),
            Self::CubicBezTo {
                control1,
                control2,
                point,
            } => (Some(control1), Some(control2), Some(point)),
            Self::QuadBezTo { control, point } => (Some(control), Some(point), None),
            Self::ArcTo { .. } | Self::Close => (None, None, None),
        };
        a.into_iter().chain(b).chain(c)
    }

    pub fn values(&self) -> impl Iterator<Item = &GeometryValue> + '_ {
        let arc = match self {
            Self::ArcTo {
                width_radius,
                height_radius,
                start_angle,
                swing_angle,
            } => vec![width_radius, height_radius, start_angle, swing_angle],
            _ => Vec::new(),
        };
        self.points()
            .flat_map(|point| [&point.x, &point.y])
            .chain(arc)
    }
}

fn default_true() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_true(value: &bool) -> bool {
    *value
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShapePath {
    #[serde(default)]
    pub width_emu: i64,
    #[serde(default)]
    pub height_emu: i64,
    #[serde(default, skip_serializing_if = "PathFill::is_norm")]
    pub fill: PathFill,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub stroke: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub extrusion_ok: bool,
    pub commands: Vec<ShapePathCommand>,
}

impl ShapePath {
    #[must_use]
    pub fn new(commands: Vec<ShapePathCommand>) -> Self {
        Self {
            width_emu: 0,
            height_emu: 0,
            fill: PathFill::Norm,
            stroke: true,
            extrusion_ok: true,
            commands,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GeometryRect {
    pub left: GeometryValue,
    pub top: GeometryValue,
    pub right: GeometryValue,
    pub bottom: GeometryValue,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AdjustHandle {
    #[serde(rename_all = "camelCase")]
    Xy {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        guide_x: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_x: Option<GeometryValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_x: Option<GeometryValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        guide_y: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_y: Option<GeometryValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_y: Option<GeometryValue>,
        position: GeometryPoint,
    },
    #[serde(rename_all = "camelCase")]
    Polar {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        guide_radius: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_radius: Option<GeometryValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_radius: Option<GeometryValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        guide_angle: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_angle: Option<GeometryValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_angle: Option<GeometryValue>,
        position: GeometryPoint,
    },
}

impl AdjustHandle {
    #[must_use]
    pub fn position(&self) -> &GeometryPoint {
        match self {
            Self::Xy { position, .. } | Self::Polar { position, .. } => position,
        }
    }

    #[must_use]
    pub fn guides(&self) -> [Option<&str>; 2] {
        match self {
            Self::Xy {
                guide_x, guide_y, ..
            } => [guide_x.as_deref(), guide_y.as_deref()],
            Self::Polar {
                guide_radius,
                guide_angle,
                ..
            } => [guide_radius.as_deref(), guide_angle.as_deref()],
        }
    }

    #[must_use]
    pub fn bounds(&self) -> [(Option<&GeometryValue>, Option<&GeometryValue>); 2] {
        match self {
            Self::Xy {
                min_x,
                max_x,
                min_y,
                max_y,
                ..
            } => [
                (min_x.as_ref(), max_x.as_ref()),
                (min_y.as_ref(), max_y.as_ref()),
            ],
            Self::Polar {
                min_radius,
                max_radius,
                min_angle,
                max_angle,
                ..
            } => [
                (min_radius.as_ref(), max_radius.as_ref()),
                (min_angle.as_ref(), max_angle.as_ref()),
            ],
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectionSite {
    pub angle: GeometryValue,
    pub position: GeometryPoint,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[non_exhaustive]
pub struct CustomGeometry {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<ShapeAdjustment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handles: Vec<AdjustHandle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<ConnectionSite>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_rect: Option<GeometryRect>,
    pub paths: Vec<ShapePath>,
    #[serde(default, skip_serializing_if = "FillRule::is_non_zero")]
    pub fill_rule: FillRule,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FillRule {
    #[default]
    NonZero,
    EvenOdd,
}

impl FillRule {
    #[must_use]
    pub const fn is_non_zero(&self) -> bool {
        matches!(self, Self::NonZero)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CustomGeometryCurrent {
    #[serde(default)]
    guides: Vec<ShapeAdjustment>,
    #[serde(default)]
    handles: Vec<AdjustHandle>,
    #[serde(default)]
    connections: Vec<ConnectionSite>,
    #[serde(default)]
    text_rect: Option<GeometryRect>,
    paths: Vec<ShapePath>,
    #[serde(default)]
    fill_rule: FillRule,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CustomGeometryWire {
    Current(CustomGeometryCurrent),
    SinglePath(ShapePath),
}

impl<'de> Deserialize<'de> for CustomGeometry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match CustomGeometryWire::deserialize(deserializer)? {
            CustomGeometryWire::Current(current) => Self {
                guides: current.guides,
                handles: current.handles,
                connections: current.connections,
                text_rect: current.text_rect,
                paths: current.paths,
                fill_rule: current.fill_rule,
            },
            CustomGeometryWire::SinglePath(path) => Self {
                paths: vec![path],
                ..Self::default()
            },
        })
    }
}

impl CustomGeometry {
    #[must_use]
    pub fn single_path(path: ShapePath) -> Self {
        Self::from_paths(vec![path])
    }

    #[must_use]
    pub fn from_paths(paths: Vec<ShapePath>) -> Self {
        Self {
            paths,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn with_text_rect(mut self, text_rect: Option<GeometryRect>) -> Self {
        self.text_rect = text_rect;
        self
    }

    #[must_use]
    pub fn with_fill_rule(mut self, fill_rule: FillRule) -> Self {
        self.fill_rule = fill_rule;
        self
    }

    pub fn check(&self, adjustments: &[ShapeAdjustment]) -> Result<(), &'static str> {
        let bounded = |ok: bool, property: &'static str| if ok { Ok(()) } else { Err(property) };
        bounded(
            !self.paths.is_empty() && self.paths.len() <= MAX_SHAPE_PATHS,
            "group.shape.path.paths",
        )?;
        bounded(
            self.guides.len() <= MAX_SHAPE_GUIDES,
            "group.shape.path.guides",
        )?;
        bounded(
            self.handles.len() <= MAX_SHAPE_HANDLES,
            "group.shape.path.handles",
        )?;
        bounded(
            self.connections.len() <= MAX_SHAPE_CONNECTIONS,
            "group.shape.path.connections",
        )?;
        let commands: usize = self.paths.iter().map(|path| path.commands.len()).sum();
        bounded(
            commands <= MAX_SHAPE_PATH_COMMANDS,
            "group.shape.path.commands",
        )?;
        for guide in &self.guides {
            bounded(
                !guide.name.is_empty()
                    && guide.name.len() <= MAX_SHAPE_GUIDE_NAME_BYTES
                    && !guide.formula.is_empty()
                    && guide.formula.len() <= super::MAX_SHAPE_FORMULA_BYTES,
                "group.shape.path.guide",
            )?;
        }
        for path in &self.paths {
            bounded(
                matches!(path.commands.first(), Some(ShapePathCommand::MoveTo { .. })),
                "group.shape.path.commands.first",
            )?;
            bounded(
                (0..=MAX_EMU).contains(&path.width_emu) && (0..=MAX_EMU).contains(&path.height_emu),
                "group.shape.path.extent",
            )?;
            for value in path.commands.iter().flat_map(ShapePathCommand::values) {
                bounded(value.in_bounds(), "group.shape.path.point")?;
            }
        }
        let mut values: Vec<&GeometryValue> = Vec::new();
        for handle in &self.handles {
            values.extend([&handle.position().x, &handle.position().y]);
            for (min, max) in handle.bounds() {
                values.extend(min.into_iter().chain(max));
            }
            for guide in handle.guides().into_iter().flatten() {
                bounded(
                    !guide.is_empty() && guide.len() <= MAX_SHAPE_GUIDE_NAME_BYTES,
                    "group.shape.path.handle",
                )?;
            }
        }
        for site in &self.connections {
            values.extend([&site.angle, &site.position.x, &site.position.y]);
        }
        if let Some(rect) = &self.text_rect {
            values.extend([&rect.left, &rect.top, &rect.right, &rect.bottom]);
        }
        for value in values {
            bounded(value.in_bounds(), "group.shape.path.point")?;
        }
        bounded(
            super::GeometryProgram::compile(adjustments, self).is_ok(),
            "group.shape.path.formula",
        )
    }
}
