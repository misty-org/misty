use crate::docs::model::NodeId;
use crate::docs::model::v1::FillRule;
use crate::docs::model::v1::SectionId;
use crate::docs::model::v1::{DashStyle, Fill, LineEnd, PathFill};
use serde::{Deserialize, Serialize};

use crate::docs::layout::block::{BlockFragment, ResolvedEdge};
use crate::docs::layout::display::PathCommand;
use crate::docs::layout::display::ShapeTransform;
use crate::docs::layout::model::ModelPos;
use crate::docs::layout::text::{GlyphRun, TextBoxStroke};
use crate::docs::layout::units::{Point, Rect, Size, Twip};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Deserialize, Serialize)]
pub struct FlowPos {
    pub fragment: u32,
    pub line: u32,
}

impl FlowPos {
    #[must_use]
    pub fn at(fragment: u32) -> Self {
        Self { fragment, line: 0 }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct FlowSpan {
    pub start: FlowPos,
    pub end: FlowPos,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct PlacedFragment {
    pub fragment: BlockFragment,
    pub rect: Rect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<SectionId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Deserialize, Serialize)]
pub struct AnchorZ {
    pub relative_height: u32,
    pub order: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct AnchorStroke {
    pub color: [u8; 4],
    pub width: Twip,
    #[serde(default = "solid_dash", skip_serializing_if = "is_solid_dash")]
    pub dash: DashStyle,
}

fn solid_dash() -> DashStyle {
    DashStyle::Solid
}

fn is_solid_dash(dash: &DashStyle) -> bool {
    matches!(dash, DashStyle::Solid)
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum AnchorContent {
    Image {
        media: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crop: Option<crate::docs::model::v1::CropRect>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        border: Option<AnchorStroke>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opacity: Option<u32>,
    },
    Rectangle {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Fill>,
        stroke: Option<AnchorStroke>,
    },
    Ellipse {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Fill>,
        stroke: Option<AnchorStroke>,
    },
    RoundedRectangle {
        radius: Twip,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Fill>,
        stroke: Option<AnchorStroke>,
    },
    Path {
        paths: Vec<AnchorPath>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Fill>,
        stroke: Option<AnchorStroke>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head_end: Option<LineEnd>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail_end: Option<LineEnd>,
    },
    Line {
        from: Point,
        to: Point,
        stroke: AnchorStroke,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head_end: Option<LineEnd>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail_end: Option<LineEnd>,
    },
    TextBox {
        blocks: Vec<BlockFragment>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Fill>,
        border: Option<TextBoxStroke>,
        content_layout: crate::docs::layout::text::TextBoxContentLayout,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backdrop: Option<Box<AnchorContent>>,
        #[serde(default, skip_serializing_if = "TextOrientation::is_upright")]
        orientation: TextOrientation,
    },
    Table {
        rows: Vec<BlockFragment>,
    },
    Chart {
        primitives: Vec<crate::docs::layout::text::ChartPrimitive>,
    },
}

pub const FULL_TURN: i32 = 21_600_000;
pub const QUARTER_TURN: i32 = 5_400_000;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct TextOrientation {
    #[serde(default, skip_serializing_if = "is_zero_rotation")]
    pub rotation: i32,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub exchanged: bool,
}

fn is_zero_rotation(rotation: &i32) -> bool {
    *rotation == 0
}

impl TextOrientation {
    #[must_use]
    pub fn new(rotation: i64, exchanged: bool) -> Self {
        let folded = rotation.rem_euclid(i64::from(FULL_TURN));
        Self {
            rotation: i32::try_from(folded).unwrap_or(0),
            exchanged,
        }
    }

    #[must_use]
    pub fn is_upright(&self) -> bool {
        self.rotation == 0 && !self.exchanged
    }

    #[must_use]
    pub fn content_box(&self, frame: Rect) -> Rect {
        if !self.exchanged {
            return frame;
        }
        let (width, height) = (frame.size.width.raw(), frame.size.height.raw());
        let centre_x = frame.origin.x.raw() + width / 2;
        let centre_y = frame.origin.y.raw() + height / 2;
        Rect::new(
            Point::new(Twip(centre_x - height / 2), Twip(centre_y - width / 2)),
            Size::new(Twip(height), Twip(width)),
        )
    }

    #[must_use]
    pub fn transform(&self, frame: Rect) -> Option<ShapeTransform> {
        (self.rotation != 0).then(|| ShapeTransform {
            rotation: self.rotation,
            flip_h: false,
            flip_v: false,
            center: Point::new(
                Twip(frame.origin.x.raw() + frame.size.width.raw() / 2),
                Twip(frame.origin.y.raw() + frame.size.height.raw() / 2),
            ),
        })
    }

    #[must_use]
    pub fn to_content(&self, frame: Rect, point: Point) -> Point {
        let cx = i64::from(frame.origin.x.raw()) * 2 + i64::from(frame.size.width.raw());
        let cy = i64::from(frame.origin.y.raw()) * 2 + i64::from(frame.size.height.raw());
        let dx = i64::from(point.x.raw()) * 2 - cx;
        let dy = i64::from(point.y.raw()) * 2 - cy;
        let (ux, uy) = match self.rotation {
            0 => (dx, dy),
            QUARTER_TURN => (dy, -dx),
            r if r == 2 * QUARTER_TURN => (-dx, -dy),
            r if r == 3 * QUARTER_TURN => (-dy, dx),
            r => {
                let angle = f64::from(r) / 60_000.0 * core::f64::consts::PI / 180.0;
                let (sin, cos) = angle.sin_cos();
                #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
                {
                    let (x, y) = (dx as f64, dy as f64);
                    (
                        (x * cos + y * sin).round() as i64,
                        (-x * sin + y * cos).round() as i64,
                    )
                }
            }
        };
        let clamp = |v: i64| Twip(i32::try_from(v.div_euclid(2)).unwrap_or(i32::MAX));
        Point::new(clamp(ux + cx), clamp(uy + cy))
    }

    #[must_use]
    pub fn to_page(&self, frame: Rect, point: Point) -> Point {
        let cx = i64::from(frame.origin.x.raw()) * 2 + i64::from(frame.size.width.raw());
        let cy = i64::from(frame.origin.y.raw()) * 2 + i64::from(frame.size.height.raw());
        let ux = i64::from(point.x.raw()) * 2 - cx;
        let uy = i64::from(point.y.raw()) * 2 - cy;
        let quarter = ((i64::from(self.rotation) + i64::from(QUARTER_TURN) / 2)
            / i64::from(QUARTER_TURN))
        .rem_euclid(4);
        let (dx, dy) = match quarter {
            0 => (ux, uy),
            1 => (-uy, ux),
            2 => (-ux, -uy),
            _ => (uy, -ux),
        };
        let clamp = |v: i64| Twip(i32::try_from(v.div_euclid(2)).unwrap_or(i32::MAX));
        Point::new(clamp(dx + cx), clamp(dy + cy))
    }

    #[must_use]
    pub fn rect_to_page(&self, frame: Rect, rect: Rect) -> Rect {
        let a = self.to_page(frame, rect.origin);
        let b = self.to_page(
            frame,
            Point::new(
                rect.origin.x + rect.size.width,
                rect.origin.y + rect.size.height,
            ),
        );
        let (left, right) = (a.x.raw().min(b.x.raw()), a.x.raw().max(b.x.raw()));
        let (top, bottom) = (a.y.raw().min(b.y.raw()), a.y.raw().max(b.y.raw()));
        Rect::new(
            Point::new(Twip(left), Twip(top)),
            Size::new(Twip(right - left), Twip(bottom - top)),
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct AnchorPath {
    pub commands: Vec<PathCommand>,
    #[serde(default, skip_serializing_if = "is_norm_fill")]
    pub fill: PathFill,
    pub stroke: bool,
    #[serde(default, skip_serializing_if = "FillRule::is_non_zero")]
    pub fill_rule: FillRule,
}

fn is_norm_fill(fill: &PathFill) -> bool {
    *fill == PathFill::Norm
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct PlacedAnchor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<NodeId>,
    pub content: AnchorContent,
    pub rect: Rect,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub behind_doc: bool,
    pub z: AnchorZ,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<ShapeTransform>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<crate::docs::model::v1::ShapeShadow>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct ResolvedPageBorders {
    pub rect: Rect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<ResolvedEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<ResolvedEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<ResolvedEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<ResolvedEdge>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct PlacedLineNumber {
    pub number: u32,
    pub run: GlyphRun,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct PlacedWatermark {
    pub content: PlacedWatermarkContent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<ShapeTransform>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum PlacedWatermarkContent {
    Text {
        runs: Vec<GlyphRun>,
    },
    Picture {
        media: String,
        rect: Rect,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opacity: Option<u32>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ColumnSeparator {
    pub x: Twip,
    pub top: Twip,
    pub bottom: Twip,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Page {
    pub number: u32,
    pub section: SectionId,
    pub page_size: Size,
    pub content_area: Rect,
    pub placed: Vec<PlacedFragment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub header: Vec<PlacedFragment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub footer: Vec<PlacedFragment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anchored: Vec<PlacedAnchor>,
    pub footnotes: Vec<PlacedFragment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub separators: Vec<ColumnSeparator>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_borders: Option<ResolvedPageBorders>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line_numbers: Vec<PlacedLineNumber>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<PlacedWatermark>,
    pub start: ModelPos,
    pub end: ModelPos,
    pub flow: FlowSpan,
}

impl Page {
    pub fn clear_post_pagination(&mut self) {
        self.header.clear();
        self.footer.clear();
        self.anchored.clear();
        self.footnotes.clear();
        self.line_numbers.clear();
        self.page_borders = None;
        self.watermark = None;
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct PaginatedLayout {
    pub pages: Vec<Page>,
}

impl PaginatedLayout {
    #[must_use]
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
}
