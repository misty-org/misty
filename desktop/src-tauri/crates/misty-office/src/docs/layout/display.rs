use crate::docs::model::v1::FillRule;
use crate::docs::model::v1::{CropRect, DashStyle, LineEnd};
use serde::{Deserialize, Serialize};

use crate::docs::layout::text::GlyphRun;
use crate::docs::layout::units::{Point, Rect, Twip};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const BLACK: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };

    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct Stroke {
    pub color: Color,
    pub width: f32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Fill {
    Solid(Color),
    Gradient(Gradient),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Gradient {
    pub stops: Vec<GradientStop>,
    pub kind: GradientKind,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct GradientStop {
    pub position: f32,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub enum GradientKind {
    Linear { angle_deg: f32 },
    Radial,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct ShapeOutline {
    pub color: Color,
    pub width: f32,
    pub dash: DashStyle,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum PathCommand {
    MoveTo {
        point: Point,
    },
    LineTo {
        point: Point,
    },
    CubicTo {
        control1: Point,
        control2: Point,
        point: Point,
    },
    QuadTo {
        control: Point,
        point: Point,
    },
    Close,
}

impl PathCommand {
    #[must_use]
    pub fn endpoint(self) -> Option<Point> {
        match self {
            Self::MoveTo { point }
            | Self::LineTo { point }
            | Self::CubicTo { point, .. }
            | Self::QuadTo { point, .. } => Some(point),
            Self::Close => None,
        }
    }

    #[must_use]
    pub fn is_segment(self) -> bool {
        !matches!(self, Self::MoveTo { .. } | Self::Close)
    }

    pub fn points(self) -> impl Iterator<Item = Point> {
        let (a, b, c) = match self {
            Self::MoveTo { point } | Self::LineTo { point } => (Some(point), None, None),
            Self::CubicTo {
                control1,
                control2,
                point,
            } => (Some(control1), Some(control2), Some(point)),
            Self::QuadTo { control, point } => (Some(control), Some(point), None),
            Self::Close => (None, None, None),
        };
        a.into_iter().chain(b).chain(c)
    }

    #[must_use]
    pub fn map(self, shift: impl Fn(Point) -> Point) -> Self {
        match self {
            Self::MoveTo { point } => Self::MoveTo {
                point: shift(point),
            },
            Self::LineTo { point } => Self::LineTo {
                point: shift(point),
            },
            Self::CubicTo {
                control1,
                control2,
                point,
            } => Self::CubicTo {
                control1: shift(control1),
                control2: shift(control2),
                point: shift(point),
            },
            Self::QuadTo { control, point } => Self::QuadTo {
                control: shift(control),
                point: shift(point),
            },
            Self::Close => Self::Close,
        }
    }
}

#[must_use]
pub fn open_path_ends(commands: &[PathCommand]) -> Option<((Point, Point), (Point, Point))> {
    if commands.contains(&PathCommand::Close) {
        return None;
    }
    let start = commands.first()?.endpoint()?;
    let start_toward = commands
        .iter()
        .skip(1)
        .flat_map(|command| command.points())
        .find(|point| *point != start)?;
    let end = commands.last()?.endpoint()?;
    let named: Vec<Point> = commands
        .iter()
        .flat_map(|command| command.points())
        .collect();
    let end_from = named.iter().rev().find(|point| **point != end).copied()?;
    Some(((start, start_toward), (end, end_from)))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum ShapeGeometry {
    Rect {
        rect: Rect,
    },
    Ellipse {
        rect: Rect,
    },
    RoundedRect {
        rect: Rect,
        radius: Twip,
    },
    Path {
        commands: Vec<PathCommand>,
        closed: bool,
        #[serde(default, skip_serializing_if = "FillRule::is_non_zero")]
        fill_rule: FillRule,
    },
    Line {
        from: Point,
        to: Point,
    },
}

impl ShapeGeometry {
    #[must_use]
    pub fn translated(&self, dx: Twip, dy: Twip) -> Self {
        let shift = |point: Point| {
            Point::new(
                Twip(point.x.raw().saturating_add(dx.raw())),
                Twip(point.y.raw().saturating_add(dy.raw())),
            )
        };
        let moved = |rect: Rect| Rect::new(shift(rect.origin), rect.size);
        match self {
            Self::Rect { rect } => Self::Rect { rect: moved(*rect) },
            Self::Ellipse { rect } => Self::Ellipse { rect: moved(*rect) },
            Self::RoundedRect { rect, radius } => Self::RoundedRect {
                rect: moved(*rect),
                radius: *radius,
            },
            Self::Path {
                commands,
                closed,
                fill_rule,
            } => Self::Path {
                commands: commands.iter().map(|command| command.map(shift)).collect(),
                closed: *closed,
                fill_rule: *fill_rule,
            },
            Self::Line { from, to } => Self::Line {
                from: shift(*from),
                to: shift(*to),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ShapeTransform {
    #[serde(default, skip_serializing_if = "is_zero_rotation")]
    pub rotation: i32,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_h: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_v: bool,
    pub center: Point,
}

fn is_zero_rotation(rotation: &i32) -> bool {
    *rotation == 0
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum PaintItem {
    Glyphs {
        run: GlyphRun,
    },
    Rect {
        rect: Rect,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    },
    Ellipse {
        rect: Rect,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    },
    RoundedRect {
        rect: Rect,
        radius: Twip,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    },
    Polygon {
        points: Vec<Point>,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    },
    Image {
        media: String,
        rect: Rect,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crop: Option<CropRect>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transform: Option<ShapeTransform>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opacity: Option<u32>,
    },
    Line {
        from: Point,
        to: Point,
        stroke: Stroke,
    },
    Shape {
        geometry: ShapeGeometry,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Fill>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<ShapeOutline>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head_end: Option<LineEnd>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail_end: Option<LineEnd>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transform: Option<ShapeTransform>,
    },
    Shadow {
        geometry: ShapeGeometry,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        filled: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_width: Option<f32>,
        color: Color,
        offset: Point,
        blur: Twip,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transform: Option<ShapeTransform>,
    },
    PushClip(Rect),
    PopClip,
    PushLayer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transform: Option<ShapeTransform>,
        #[serde(default)]
        blend: LayerBlend,
    },
    PopLayer,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerBlend {
    #[default]
    Normal,
    Multiply,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct DisplayList {
    pub items: Vec<PaintItem>,
}

impl PaintItem {
    pub fn translate(&mut self, dx: Twip, dy: Twip) {
        let shift = |point: &mut Point| {
            point.x = Twip(point.x.0.saturating_add(dx.0));
            point.y = Twip(point.y.0.saturating_add(dy.0));
        };
        let shift_centre = |transform: &mut Option<ShapeTransform>| {
            if let Some(transform) = transform {
                shift(&mut transform.center);
            }
        };
        match self {
            Self::Glyphs { run } => shift(&mut run.origin),
            Self::Rect { rect, .. }
            | Self::Ellipse { rect, .. }
            | Self::RoundedRect { rect, .. }
            | Self::PushClip(rect) => shift(&mut rect.origin),
            Self::Polygon { points, .. } => points.iter_mut().for_each(shift),
            Self::Image {
                rect, transform, ..
            } => {
                shift(&mut rect.origin);
                shift_centre(transform);
            }
            Self::Line { from, to, .. } => {
                shift(from);
                shift(to);
            }
            Self::Shape {
                geometry,
                transform,
                ..
            }
            | Self::Shadow {
                geometry,
                transform,
                ..
            } => {
                *geometry = geometry.translated(dx, dy);
                shift_centre(transform);
            }
            Self::PushLayer { transform, .. } => shift_centre(transform),
            Self::PopClip | Self::PopLayer => {}
        }
    }
}

impl DisplayList {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, item: PaintItem) {
        self.items.push(item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_constructors() {
        assert_eq!(
            Color::rgb(1, 2, 3),
            Color {
                r: 1,
                g: 2,
                b: 3,
                a: 255
            }
        );
        assert_eq!(Color::BLACK.a, 255);
    }

    #[test]
    fn display_list_round_trips_through_json() {
        let mut list = DisplayList::new();
        list.push(PaintItem::Rect {
            rect: Rect::default(),
            fill: Some(Color::WHITE),
            stroke: None,
        });
        let json = serde_json::to_string(&list).unwrap();
        let back: DisplayList = serde_json::from_str(&json).unwrap();
        assert_eq!(back.items.len(), 1);
    }
}
