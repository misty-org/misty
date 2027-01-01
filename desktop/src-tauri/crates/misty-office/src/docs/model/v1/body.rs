use serde::{Deserialize, Serialize};

use super::FieldRangeId;
use super::SharedParagraphProperties;
use super::SharedRunProperties;
use super::{
    BookmarkId, BreakKind, CommentId, CustomGeometry, MediaId, NoteId, RunProperties, Table,
};
use crate::docs::model::NodeId;

pub const MAX_EMU: i64 = 27_273_042_316_900;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Run {
    pub id: NodeId,
    pub properties: SharedRunProperties,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Tab {
    pub id: NodeId,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Break {
    pub id: NodeId,
    pub kind: BreakKind,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoBreakHyphen {
    pub id: NodeId,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SoftHyphen {
    pub id: NodeId,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PositionalTabAlignment {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PositionalTabRelativeTo {
    Margin,
    Indent,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PositionalTabLeader {
    None,
    Dot,
    Hyphen,
    Underscore,
    MiddleDot,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PositionalTab {
    pub id: NodeId,
    pub alignment: PositionalTabAlignment,
    pub relative_to: PositionalTabRelativeTo,
    pub leader: PositionalTabLeader,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HorizontalRuleAlign {
    Left,
    Center,
    Right,
}

pub const HR_FULL_WIDTH_PERMILLE: u16 = 1000;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HorizontalRule {
    pub id: NodeId,
    pub align: HorizontalRuleAlign,
    pub width_permille: u16,
    pub thickness_emu: i64,
    pub color: Rgba,
}

pub const MAX_SYMBOL_FONT_LEN: usize = 255;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Symbol {
    pub id: NodeId,
    pub font: String,
    pub char: u32,
    #[serde(default, skip_serializing_if = "is_default_run_properties")]
    pub properties: SharedRunProperties,
}

fn is_default_run_properties(properties: &SharedRunProperties) -> bool {
    **properties == RunProperties::default()
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Extent {
    pub width_emu: i64,
    pub height_emu: i64,
}

pub const CROP_FULL: i32 = 100_000;

pub const OPACITY_FULL: u32 = 100_000;

pub const CROP_MIN: i32 = -CROP_FULL;
pub const CROP_MAX: i32 = 2 * CROP_FULL;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CropRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl CropRect {
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.left == 0 && self.top == 0 && self.right == 0 && self.bottom == 0
    }

    #[must_use]
    pub fn clamped(self) -> Self {
        let clamp = |v: i32| v.clamp(CROP_MIN, CROP_MAX);
        Self {
            left: clamp(self.left),
            top: clamp(self.top),
            right: clamp(self.right),
            bottom: clamp(self.bottom),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Drawing {
    pub id: NodeId,
    pub media: MediaId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extent: Option<Extent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<CropRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<DrawingHyperlink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<ShapeStroke>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_h: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_v: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<i32>,
}

pub const MAX_DESCR_BYTES: usize = 2048;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HorizontalAnchor {
    Page,
    Margin,
    Column,
    Character,
    LeftMargin,
    RightMargin,
    InsideMargin,
    OutsideMargin,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VerticalAnchor {
    Page,
    Margin,
    Paragraph,
    Line,
    TopMargin,
    BottomMargin,
    InsideMargin,
    OutsideMargin,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HorizontalAlign {
    Left,
    Center,
    Right,
    Inside,
    Outside,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VerticalAlign {
    Top,
    Center,
    Bottom,
    Inside,
    Outside,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HorizontalPosition {
    Offset(i64),
    Align(HorizontalAlign),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerticalPosition {
    Offset(i64),
    Align(VerticalAlign),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WrapMode {
    Square,
    Tight,
    Through,
    TopAndBottom,
    None,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WrapSide {
    BothSides,
    Left,
    Right,
    Largest,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnchorHorizontal {
    pub relative_from: HorizontalAnchor,
    pub position: HorizontalPosition,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnchorVertical {
    pub relative_from: VerticalAnchor,
    pub position: VerticalPosition,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WrapDistances {
    pub top_emu: i64,
    pub bottom_emu: i64,
    pub start_emu: i64,
    pub end_emu: i64,
}

impl WrapDistances {
    #[must_use]
    pub fn is_zero(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DrawingAnchor {
    pub horizontal: AnchorHorizontal,
    pub vertical: AnchorVertical,
    pub wrap: WrapMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap_text: Option<WrapSide>,
    #[serde(default, skip_serializing_if = "WrapDistances::is_zero")]
    pub wrap_distances: WrapDistances,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap_polygon: Option<Vec<PointEmu>>,
    pub behind_doc: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub allow_overlap: bool,
}

const fn default_true() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_true(value: &bool) -> bool {
    *value
}

impl DrawingAnchor {
    #[must_use]
    pub fn wrap_side(&self) -> WrapSide {
        self.wrap_text.unwrap_or(WrapSide::BothSides)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnchoredDrawing {
    pub id: NodeId,
    pub media: MediaId,
    pub extent: Extent,
    pub anchor: DrawingAnchor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<CropRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<DrawingHyperlink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<ShapeStroke>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_h: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_v: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<i32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    Solid(Rgba),
    Gradient {
        stops: Vec<GradientStop>,
        kind: GradientKind,
    },
}

impl Fill {
    #[must_use]
    pub fn flat_color(&self) -> Rgba {
        match self {
            Fill::Solid(color) => *color,
            Fill::Gradient { stops, .. } => stops.first().map_or(
                Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 255,
                },
                |stop| stop.color,
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GradientStop {
    pub position: i32,
    pub color: Rgba,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientKind {
    Linear { angle: i32 },
    Radial,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PointEmu {
    pub x_emu: i64,
    pub y_emu: i64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShapeStroke {
    pub color: Rgba,
    pub width_emu: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<DashStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_end: Option<LineEnd>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail_end: Option<LineEnd>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShadowAlignment {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl ShadowAlignment {
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::TopLeft => "tl",
            Self::Top => "t",
            Self::TopRight => "tr",
            Self::Left => "l",
            Self::Center => "ctr",
            Self::Right => "r",
            Self::BottomLeft => "bl",
            Self::Bottom => "b",
            Self::BottomRight => "br",
        }
    }

    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        Some(match token {
            "tl" => Self::TopLeft,
            "t" => Self::Top,
            "tr" => Self::TopRight,
            "l" => Self::Left,
            "ctr" => Self::Center,
            "r" => Self::Right,
            "bl" => Self::BottomLeft,
            "b" => Self::Bottom,
            "br" => Self::BottomRight,
            _ => return None,
        })
    }
}

pub const SHADOW_FULL_TURN: i32 = 21_600_000;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShapeShadow {
    pub color: Rgba,
    #[serde(default)]
    pub blur_rad_emu: i64,
    #[serde(default)]
    pub dist_emu: i64,
    #[serde(default)]
    pub dir: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alignment: Option<ShadowAlignment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rot_with_shape: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sx: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sy: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kx: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ky: Option<i32>,
}

impl ShapeShadow {
    #[must_use]
    pub fn rotates_with_shape(&self) -> bool {
        self.rot_with_shape.unwrap_or(true)
    }

    #[must_use]
    pub fn offset_emu(&self) -> (f64, f64) {
        #[allow(clippy::cast_precision_loss)]
        let dist = self.dist_emu as f64;
        let radians = (f64::from(self.dir) / 60_000.0).to_radians();
        (dist * radians.cos(), dist * radians.sin())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DashStyle {
    Solid,
    Dot,
    Dash,
    LargeDash,
    DashDot,
    LargeDashDot,
    LargeDashDotDot,
    SystemDash,
    SystemDot,
    SystemDashDot,
    SystemDashDotDot,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineEnd {
    pub kind: LineEndKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<LineEndSize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<LineEndSize>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineEndKind {
    None,
    Triangle,
    Stealth,
    Diamond,
    Oval,
    Arrow,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineEndSize {
    Small,
    Medium,
    Large,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShapeGeometry {
    #[default]
    Rectangle,
    RoundRectangle,
    Ellipse,
    Triangle,
    RightTriangle,
    Diamond,
    Line,
    Pentagon,
    Hexagon,
    Octagon,
    Star5,
    Star4,
    RightArrow,
    LeftArrow,
    UpArrow,
    DownArrow,
    LeftRightArrow,
    Parallelogram,
    Trapezoid,
    Chevron,
    HomePlate,
    Plus,
    Other,
}

impl ShapeGeometry {
    pub const TYPED: [Self; 22] = [
        Self::Rectangle,
        Self::RoundRectangle,
        Self::Ellipse,
        Self::Triangle,
        Self::RightTriangle,
        Self::Diamond,
        Self::Line,
        Self::Pentagon,
        Self::Hexagon,
        Self::Octagon,
        Self::Star5,
        Self::Star4,
        Self::RightArrow,
        Self::LeftArrow,
        Self::UpArrow,
        Self::DownArrow,
        Self::LeftRightArrow,
        Self::Parallelogram,
        Self::Trapezoid,
        Self::Chevron,
        Self::HomePlate,
        Self::Plus,
    ];

    #[must_use]
    pub const fn preset_token(self) -> Option<&'static str> {
        Some(match self {
            Self::Rectangle => "rect",
            Self::RoundRectangle => "roundRect",
            Self::Ellipse => "ellipse",
            Self::Triangle => "triangle",
            Self::RightTriangle => "rtTriangle",
            Self::Diamond => "diamond",
            Self::Line => "line",
            Self::Pentagon => "pentagon",
            Self::Hexagon => "hexagon",
            Self::Octagon => "octagon",
            Self::Star5 => "star5",
            Self::Star4 => "star4",
            Self::RightArrow => "rightArrow",
            Self::LeftArrow => "leftArrow",
            Self::UpArrow => "upArrow",
            Self::DownArrow => "downArrow",
            Self::LeftRightArrow => "leftRightArrow",
            Self::Parallelogram => "parallelogram",
            Self::Trapezoid => "trapezoid",
            Self::Chevron => "chevron",
            Self::HomePlate => "homePlate",
            Self::Plus => "plus",
            Self::Other => return None,
        })
    }

    #[must_use]
    pub fn from_preset_token(token: &str) -> Option<Self> {
        if token == "straightConnector1" {
            return Some(Self::Line);
        }
        Self::TYPED
            .into_iter()
            .find(|geometry| geometry.preset_token() == Some(token))
    }
}

pub const MAX_SHAPE_PRESET_BYTES: usize = 64;

pub const MAX_SHAPE_ADJUSTMENTS: usize = 32;

pub const MAX_SHAPE_GUIDE_NAME_BYTES: usize = 64;

pub const MAX_SHAPE_FORMULA_BYTES: usize = 256;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShapeAdjustment {
    pub name: String,
    pub formula: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GroupTransform {
    pub offset: PointEmu,
    pub extent: Extent,
    pub child_offset: PointEmu,
    pub child_extent: Extent,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_h: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_v: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<i32>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GroupPicture {
    pub id: NodeId,
    pub media: MediaId,
    pub offset: PointEmu,
    pub extent: Extent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<CropRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<DrawingHyperlink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<ShapeStroke>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_h: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_v: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<i32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextBoxInsets {
    pub left_emu: i32,
    pub top_emu: i32,
    pub right_emu: i32,
    pub bottom_emu: i32,
}

impl TextBoxInsets {
    pub const DEFAULT_HORIZONTAL_EMU: i32 = 91_440;
    pub const DEFAULT_VERTICAL_EMU: i32 = 45_720;

    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for TextBoxInsets {
    fn default() -> Self {
        Self {
            left_emu: Self::DEFAULT_HORIZONTAL_EMU,
            top_emu: Self::DEFAULT_VERTICAL_EMU,
            right_emu: Self::DEFAULT_HORIZONTAL_EMU,
            bottom_emu: Self::DEFAULT_VERTICAL_EMU,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextBoxVerticalAnchor {
    #[default]
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextBoxHorizontalOverflow {
    #[default]
    Overflow,
    Clip,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextBoxVerticalOverflow {
    #[default]
    Overflow,
    Clip,
    Ellipsis,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextBoxVerticalText {
    #[default]
    Horizontal,
    Vertical,
    Vertical270,
    WordArtVertical,
    EastAsianVertical,
    MongolianVertical,
    WordArtVerticalRtl,
}

impl TextBoxVerticalText {
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Horizontal => "horz",
            Self::Vertical => "vert",
            Self::Vertical270 => "vert270",
            Self::WordArtVertical => "wordArtVert",
            Self::EastAsianVertical => "eaVert",
            Self::MongolianVertical => "mongolianVert",
            Self::WordArtVerticalRtl => "wordArtVertRtl",
        }
    }

    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        [
            Self::Horizontal,
            Self::Vertical,
            Self::Vertical270,
            Self::WordArtVertical,
            Self::EastAsianVertical,
            Self::MongolianVertical,
            Self::WordArtVerticalRtl,
        ]
        .into_iter()
        .find(|value| value.token() == token)
    }

    #[must_use]
    pub const fn quarter_turns(self) -> u8 {
        match self {
            Self::Vertical | Self::EastAsianVertical | Self::MongolianVertical => 1,
            Self::Vertical270 => 3,
            Self::Horizontal | Self::WordArtVertical | Self::WordArtVerticalRtl => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum TextBoxAutoFit {
    #[default]
    None,
    Shape,
    Normal {
        #[serde(
            default = "default_text_box_font_scale",
            skip_serializing_if = "is_default_text_box_font_scale"
        )]
        font_scale: u32,
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        line_spacing_reduction: u32,
    },
}

const fn default_text_box_font_scale() -> u32 {
    100_000
}

fn is_default_text_box_font_scale(value: &u32) -> bool {
    *value == default_text_box_font_scale()
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextBoxBodyProperties {
    #[serde(default, skip_serializing_if = "TextBoxInsets::is_default")]
    pub insets: TextBoxInsets,
    #[serde(default, skip_serializing_if = "is_default_text_box_anchor")]
    pub vertical_anchor: TextBoxVerticalAnchor,
    #[serde(
        default,
        skip_serializing_if = "is_default_text_box_horizontal_overflow"
    )]
    pub horizontal_overflow: TextBoxHorizontalOverflow,
    #[serde(default, skip_serializing_if = "is_default_text_box_vertical_overflow")]
    pub vertical_overflow: TextBoxVerticalOverflow,
    #[serde(default, skip_serializing_if = "is_default_text_box_auto_fit")]
    pub auto_fit: TextBoxAutoFit,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub text_rotation: i32,
    #[serde(default, skip_serializing_if = "is_default_text_box_vertical_text")]
    pub vertical_text: TextBoxVerticalText,
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}

fn is_default_text_box_vertical_text(value: &TextBoxVerticalText) -> bool {
    *value == TextBoxVerticalText::default()
}

impl TextBoxBodyProperties {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

fn is_default_text_box_anchor(value: &TextBoxVerticalAnchor) -> bool {
    *value == TextBoxVerticalAnchor::default()
}

fn is_default_text_box_horizontal_overflow(value: &TextBoxHorizontalOverflow) -> bool {
    *value == TextBoxHorizontalOverflow::default()
}

fn is_default_text_box_vertical_overflow(value: &TextBoxVerticalOverflow) -> bool {
    *value == TextBoxVerticalOverflow::default()
}

fn is_default_text_box_auto_fit(value: &TextBoxAutoFit) -> bool {
    *value == TextBoxAutoFit::default()
}

fn is_rectangle_geometry(value: &ShapeGeometry) -> bool {
    *value == ShapeGeometry::Rectangle
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GroupTextBox {
    pub id: NodeId,
    pub offset: PointEmu,
    pub extent: Extent,
    #[serde(default, skip_serializing_if = "is_rectangle_geometry")]
    pub geometry: ShapeGeometry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adjustments: Vec<ShapeAdjustment>,
    pub blocks: Vec<BlockNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Fill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<ShapeStroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<ShapeShadow>,
    #[serde(default, skip_serializing_if = "TextBoxBodyProperties::is_default")]
    pub body_properties: TextBoxBodyProperties,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<DrawingHyperlink>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_h: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_v: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<i32>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GroupShape {
    pub id: NodeId,
    pub offset: PointEmu,
    pub extent: Extent,
    pub geometry: ShapeGeometry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adjustments: Vec<ShapeAdjustment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<CustomGeometry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Fill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<ShapeStroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<ShapeShadow>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_h: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_v: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<DrawingHyperlink>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GroupChild {
    Picture(GroupPicture),
    TextBox(GroupTextBox),
    Shape(GroupShape),
    Group(Box<WordprocessingGroup>),
}

pub const MAX_GROUP_DEPTH: u32 = 16;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WordprocessingGroup {
    pub id: NodeId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<DrawingAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_height: Option<u32>,
    pub extent: Extent,
    pub transform: GroupTransform,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<DrawingHyperlink>,
    pub children: Vec<GroupChild>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EmbeddedPart {
    pub relationship_id: String,
    pub relationship_type: String,
    pub part_name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbeddedKind {
    Chart,
    Diagram,
    OleObject,
    Other(String),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EmbeddedObject {
    pub id: NodeId,
    pub kind: EmbeddedKind,
    pub part: EmbeddedPart,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_parts: Vec<EmbeddedPart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<MediaId>,
    pub extent: Extent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prog_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<DrawingAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_height: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AltChunkProperties {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_source: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AltChunk {
    pub id: NodeId,
    pub part: EmbeddedPart,
    pub properties: AltChunkProperties,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExternalTarget {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InternalTarget {
    pub anchor: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HyperlinkTarget {
    External(ExternalTarget),
    Internal(InternalTarget),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hyperlink {
    pub id: NodeId,
    pub target: HyperlinkTarget,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    pub inlines: Vec<InlineNode>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub history: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DrawingHyperlink {
    pub target: HyperlinkTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
}

pub const MAX_FIELD_INSTRUCTION_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldUpdateState {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub dirty: bool,
}

impl FieldUpdateState {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        !self.locked && !self.dirty
    }

    pub const fn merge(&mut self, other: Self) {
        self.locked |= other.locked;
        self.dirty |= other.dirty;
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Field {
    pub id: NodeId,
    pub instruction: String,
    #[serde(default)]
    pub kind: FieldKind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inlines: Vec<InlineNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<FormFieldData>,
    #[serde(default, skip_serializing_if = "FieldUpdateState::is_empty")]
    pub update: FieldUpdateState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FieldKind {
    Page,
    NumPages,
    Date {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        format: Option<String>,
    },
    Time {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        format: Option<String>,
    },
    Ref {
        bookmark: String,
    },
    PageRef {
        bookmark: String,
    },
    Toc,
    Seq {
        name: String,
    },
    StyleRef {
        style: String,
    },
    Hyperlink {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    Other {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        keyword: String,
    },
}

impl Default for FieldKind {
    fn default() -> Self {
        FieldKind::Other {
            keyword: String::new(),
        }
    }
}

impl FieldKind {
    pub fn parse(instruction: &str) -> FieldKind {
        let tokens = tokenize_field_instruction(instruction);
        let Some(keyword) = tokens.first() else {
            return FieldKind::Other {
                keyword: String::new(),
            };
        };
        let keyword = keyword.to_ascii_uppercase();
        let arguments = &tokens[1..];
        let first_argument = || {
            arguments
                .iter()
                .find(|token| !token.starts_with('\\'))
                .cloned()
        };
        let switch_argument = |name: &str| {
            arguments
                .iter()
                .position(|token| token.eq_ignore_ascii_case(name))
                .and_then(|index| arguments.get(index + 1))
                .cloned()
        };
        match keyword.as_str() {
            "PAGE" => FieldKind::Page,
            "NUMPAGES" => FieldKind::NumPages,
            "DATE" => FieldKind::Date {
                format: switch_argument("\\@"),
            },
            "TIME" => FieldKind::Time {
                format: switch_argument("\\@"),
            },
            "TOC" => FieldKind::Toc,
            "REF" => match first_argument() {
                Some(bookmark) => FieldKind::Ref { bookmark },
                None => FieldKind::Other { keyword },
            },
            "PAGEREF" => match first_argument() {
                Some(bookmark) => FieldKind::PageRef { bookmark },
                None => FieldKind::Other { keyword },
            },
            "SEQ" => match first_argument() {
                Some(name) => FieldKind::Seq { name },
                None => FieldKind::Other { keyword },
            },
            "STYLEREF" => match first_argument() {
                Some(style) => FieldKind::StyleRef { style },
                None => FieldKind::Other { keyword },
            },
            "HYPERLINK" => FieldKind::Hyperlink {
                target: first_argument(),
            },
            _ => FieldKind::Other { keyword },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PaginatedField {
    PageNumber,
    PageCount,
}

impl PaginatedField {
    #[must_use]
    pub fn parse(instruction: &str) -> Option<Self> {
        let keyword = leading_field_token(instruction);
        if keyword.eq_ignore_ascii_case("PAGE") {
            Some(Self::PageNumber)
        } else if keyword.eq_ignore_ascii_case("NUMPAGES") {
            Some(Self::PageCount)
        } else {
            None
        }
    }
}

fn leading_field_token(instruction: &str) -> &str {
    let rest = instruction.trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        return quoted.split('"').next().unwrap_or(quoted);
    }
    let end = rest
        .find(|character: char| character.is_whitespace() || character == '"')
        .unwrap_or(rest.len());
    &rest[..end]
}

fn tokenize_field_instruction(instruction: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut characters = instruction.chars().peekable();
    while let Some(&character) = characters.peek() {
        if character.is_whitespace() {
            characters.next();
        } else if character == '"' {
            characters.next();
            let mut token = String::new();
            for character in characters.by_ref() {
                if character == '"' {
                    break;
                }
                token.push(character);
            }
            tokens.push(token);
        } else {
            let mut token = String::new();
            while let Some(&character) = characters.peek() {
                if character.is_whitespace() || character == '"' {
                    break;
                }
                token.push(character);
                characters.next();
            }
            tokens.push(token);
        }
    }
    tokens
}

pub const MAX_FORM_FIELD_STRING_BYTES: usize = 255;

pub const MAX_FORM_FIELD_ENTRIES: usize = 512;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormFieldData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calc_on_exit: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_macro: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_macro: Option<String>,
    pub kind: FormFieldKind,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum FormFieldKind {
    TextInput(FormTextInput),
    CheckBox(FormCheckBox),
    DropDown(FormDropDown),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FormTextType {
    Regular,
    Number,
    Date,
    CurrentTime,
    CurrentDate,
    Calculation,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormTextInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_type: Option<FormTextType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum FormCheckBoxSize {
    Explicit(u32),
    Auto,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormCheckBox {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<FormCheckBoxSize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
}

impl FormCheckBox {
    #[must_use]
    pub fn glyph(&self) -> char {
        if self.checked.or(self.default).unwrap_or(false) {
            '\u{2611}'
        } else {
            '\u{25A1}'
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormDropDown {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<String>,
}

pub const MAX_TEXTBOX_DEPTH: u32 = 8;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextBox {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<DrawingHyperlink>,
    pub id: NodeId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<DrawingAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extent: Option<Extent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Fill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<ShapeStroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<ShapeShadow>,
    #[serde(default, skip_serializing_if = "TextBoxBodyProperties::is_default")]
    pub body_properties: TextBoxBodyProperties,
    pub blocks: Vec<BlockNode>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    Footnote,
    Endnote,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteReference {
    pub id: NodeId,
    pub kind: NoteKind,
    pub note: NoteId,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteNumberMark {
    pub id: NodeId,
    pub kind: NoteKind,
    pub properties: SharedRunProperties,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentReference {
    pub id: NodeId,
    pub comment: CommentId,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentRangeStart {
    pub id: NodeId,
    pub comment: CommentId,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentRangeEnd {
    pub id: NodeId,
    pub comment: CommentId,
}

pub const MAX_REVISION_DEPTH: u32 = 8;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RevisionKind {
    Insertion,
    Deletion,
    MoveFrom,
    MoveTo,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ReviewProjection {
    Original,
    Final,
    #[default]
    FinalWithMarkup,
}

impl RevisionKind {
    #[must_use]
    pub const fn contributes_to(self, projection: ReviewProjection) -> bool {
        match projection {
            ReviewProjection::Original => {
                matches!(self, Self::Deletion | Self::MoveFrom)
            }
            ReviewProjection::Final | ReviewProjection::FinalWithMarkup => {
                matches!(self, Self::Insertion | Self::MoveTo)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RevisionGroup {
    pub id: NodeId,
    pub kind: RevisionGroupKind,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RevisionGroupKind {
    Typing,
    Replacement,
    Formatting,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Revision {
    pub id: NodeId,
    pub kind: RevisionKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor_group: Option<RevisionGroup>,
    pub inlines: Vec<InlineNode>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BookmarkStart {
    pub id: NodeId,
    pub bookmark: BookmarkId,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BookmarkEnd {
    pub id: NodeId,
    pub bookmark: BookmarkId,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldRangeStart {
    pub id: NodeId,
    pub field: FieldRangeId,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldRangeEnd {
    pub id: NodeId,
    pub field: FieldRangeId,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveKind {
    From,
    To,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MoveRangeStart {
    pub id: NodeId,
    pub kind: MoveKind,
    pub move_id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MoveRangeEnd {
    pub id: NodeId,
    pub kind: MoveKind,
    pub move_id: String,
}

pub const MAX_SDT_DEPTH: u32 = 8;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SdtControlKind {
    RichText,
    PlainText,
    ComboBox,
    DropDownList,
    Date,
    Picture,
    Checkbox,
    Group,
    BuildingBlockGallery,
    RepeatingSection,
    Citation,
    Bibliography,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SdtProperties {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_kind: Option<SdtControlKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock: Option<SdtLock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub showing_placeholder: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub temporary: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_binding: Option<SdtDataBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<SdtControlData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gallery: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub doc_part_unique: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_properties: Option<RunProperties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

impl SdtProperties {
    #[must_use]
    pub fn is_valid_color(value: &str) -> bool {
        value == "auto" || (value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SdtLock {
    Unlocked,
    SdtLocked,
    ContentLocked,
    SdtContentLocked,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SdtDataBinding {
    pub xpath: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_mappings: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SdtControlData {
    List(Vec<SdtListItem>),
    Date(SdtDate),
    Checkbox(SdtCheckbox),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SdtListItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SdtDate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_mapped_as: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SdtCheckbox {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub checked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_state: Option<SdtCheckboxSymbol>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unchecked_state: Option<SdtCheckboxSymbol>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SdtCheckboxSymbol {
    pub val: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BlockSdt {
    pub id: NodeId,
    pub properties: SdtProperties,
    pub blocks: Vec<BlockNode>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InlineSdt {
    pub id: NodeId,
    pub properties: SdtProperties,
    pub inlines: Vec<InlineNode>,
}

pub const MAX_MATH_BYTES: usize = 65_536;

pub const MAX_MATH_DEPTH: usize = 32;

pub const MAX_MATH_NODES: usize = 4_096;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum MathExpression {
    Row {
        children: Vec<MathExpression>,
    },
    Text {
        value: String,
    },
    Fraction {
        numerator: Box<MathExpression>,
        denominator: Box<MathExpression>,
    },
    Script {
        base: Box<MathExpression>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subscript: Option<Box<MathExpression>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        superscript: Option<Box<MathExpression>>,
    },
    Radical {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        degree: Option<Box<MathExpression>>,
        radicand: Box<MathExpression>,
    },
    Delimiter {
        open: String,
        close: String,
        content: Box<MathExpression>,
    },
    Function {
        name: Box<MathExpression>,
        argument: Box<MathExpression>,
    },
    Accent {
        accent: String,
        base: Box<MathExpression>,
    },
    Limit {
        base: Box<MathExpression>,
        limit: Box<MathExpression>,
        position: LimitPosition,
    },
    Nary {
        operator: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lower: Option<Box<MathExpression>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        upper: Option<Box<MathExpression>>,
        base: Box<MathExpression>,
    },
    Matrix {
        rows: Vec<MathMatrixRow>,
    },
    EqArray {
        rows: Vec<MathExpression>,
    },
    Bar {
        position: BarPosition,
        base: Box<MathExpression>,
    },
    GroupChar {
        character: String,
        position: GroupPosition,
        base: Box<MathExpression>,
    },
    PreScript {
        base: Box<MathExpression>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subscript: Option<Box<MathExpression>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        superscript: Option<Box<MathExpression>>,
    },
    BorderBox {
        content: Box<MathExpression>,
        #[serde(default, skip_serializing_if = "MathBorderBox::is_default")]
        borders: MathBorderBox,
    },
    Box {
        content: Box<MathExpression>,
    },
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MathBorderBox {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub hide_top: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub hide_bottom: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub hide_left: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub hide_right: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub strike_horizontal: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub strike_vertical: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub strike_bltr: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub strike_tlbr: bool,
}

impl MathBorderBox {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BarPosition {
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupPosition {
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitPosition {
    Lower,
    Upper,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MathMatrixRow {
    pub cells: Vec<MathExpression>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Math {
    pub id: NodeId,
    pub omml: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression: Option<MathExpression>,
}

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InlineNode {
    Run(Run),
    Tab(Tab),
    Break(Break),
    Drawing(Box<Drawing>),
    AnchoredDrawing(Box<AnchoredDrawing>),
    EmbeddedObject(Box<EmbeddedObject>),
    Hyperlink(Box<Hyperlink>),
    Field(Box<Field>),
    TextBox(Box<TextBox>),
    Group(Box<WordprocessingGroup>),
    NoteReference(NoteReference),
    NoteNumberMark(NoteNumberMark),
    CommentReference(CommentReference),
    CommentRangeStart(CommentRangeStart),
    CommentRangeEnd(CommentRangeEnd),
    Revision(Box<Revision>),
    BookmarkStart(BookmarkStart),
    BookmarkEnd(BookmarkEnd),
    FieldRangeStart(FieldRangeStart),
    FieldRangeEnd(FieldRangeEnd),
    MoveRangeStart(Box<MoveRangeStart>),
    MoveRangeEnd(MoveRangeEnd),
    Sdt(Box<InlineSdt>),
    Math(Box<Math>),
    Symbol(Box<Symbol>),
    HorizontalRule(HorizontalRule),
    NoBreakHyphen(NoBreakHyphen),
    SoftHyphen(SoftHyphen),
    PositionalTab(PositionalTab),
}

impl InlineNode {
    #[must_use]
    pub fn id(&self) -> NodeId {
        match self {
            Self::Run(run) => run.id,
            Self::Tab(tab) => tab.id,
            Self::Break(node) => node.id,
            Self::Drawing(drawing) => drawing.id,
            Self::AnchoredDrawing(drawing) => drawing.id,
            Self::EmbeddedObject(object) => object.id,
            Self::Hyperlink(hyperlink) => hyperlink.id,
            Self::Field(field) => field.id,
            Self::TextBox(text_box) => text_box.id,
            Self::Group(group) => group.id,
            Self::NoteReference(note) => note.id,
            Self::NoteNumberMark(mark) => mark.id,
            Self::CommentReference(comment) => comment.id,
            Self::CommentRangeStart(node) => node.id,
            Self::CommentRangeEnd(node) => node.id,
            Self::Revision(revision) => revision.id,
            Self::BookmarkStart(node) => node.id,
            Self::BookmarkEnd(node) => node.id,
            Self::FieldRangeStart(node) => node.id,
            Self::FieldRangeEnd(node) => node.id,
            Self::MoveRangeStart(node) => node.id,
            Self::MoveRangeEnd(node) => node.id,
            Self::Sdt(sdt) => sdt.id,
            Self::Math(math) => math.id,
            Self::Symbol(symbol) => symbol.id,
            Self::HorizontalRule(rule) => rule.id,
            Self::NoBreakHyphen(hyphen) => hyphen.id,
            Self::SoftHyphen(hyphen) => hyphen.id,
            Self::PositionalTab(tab) => tab.id,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Paragraph {
    pub id: NodeId,
    pub properties: SharedParagraphProperties,
    pub inlines: Vec<InlineNode>,
}

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BlockNode {
    Paragraph(Paragraph),
    Table(Box<Table>),
    Sdt(Box<BlockSdt>),
    AltChunk(Box<AltChunk>),
}

impl BlockNode {
    pub fn shrink_to_fit(&mut self) {
        match self {
            Self::Paragraph(paragraph) => shrink_inlines(&mut paragraph.inlines),
            Self::Table(table) => {
                table.grid.shrink_to_fit();
                table.rows.shrink_to_fit();
                for row in &mut table.rows {
                    row.cells.shrink_to_fit();
                    for cell in &mut row.cells {
                        shrink_blocks(&mut cell.blocks);
                    }
                }
            }
            Self::Sdt(sdt) => shrink_blocks(&mut sdt.blocks),
            Self::AltChunk(_) => {}
        }
    }
}

impl InlineNode {
    pub fn shrink_to_fit(&mut self) {
        match self {
            Self::Run(run) => run.text.shrink_to_fit(),
            Self::Hyperlink(hyperlink) => shrink_inlines(&mut hyperlink.inlines),
            Self::Field(field) => shrink_inlines(&mut field.inlines),
            Self::Revision(revision) => shrink_inlines(&mut revision.inlines),
            Self::Sdt(sdt) => shrink_inlines(&mut sdt.inlines),
            Self::TextBox(text_box) => shrink_blocks(&mut text_box.blocks),
            Self::Group(group) => shrink_group(group),
            Self::Tab(_)
            | Self::Break(_)
            | Self::Drawing(_)
            | Self::AnchoredDrawing(_)
            | Self::EmbeddedObject(_)
            | Self::NoteReference(_)
            | Self::NoteNumberMark(_)
            | Self::CommentReference(_)
            | Self::CommentRangeStart(_)
            | Self::CommentRangeEnd(_)
            | Self::BookmarkStart(_)
            | Self::BookmarkEnd(_)
            | Self::FieldRangeStart(_)
            | Self::FieldRangeEnd(_)
            | Self::MoveRangeStart(_)
            | Self::MoveRangeEnd(_)
            | Self::Math(_)
            | Self::Symbol(_)
            | Self::HorizontalRule(_)
            | Self::NoBreakHyphen(_)
            | Self::SoftHyphen(_)
            | Self::PositionalTab(_) => {}
        }
    }
}

pub(super) fn shrink_blocks(blocks: &mut Vec<BlockNode>) {
    blocks.shrink_to_fit();
    for block in blocks.iter_mut() {
        block.shrink_to_fit();
    }
}

fn shrink_inlines(inlines: &mut Vec<InlineNode>) {
    inlines.shrink_to_fit();
    for inline in inlines.iter_mut() {
        inline.shrink_to_fit();
    }
}

fn shrink_group(group: &mut WordprocessingGroup) {
    group.children.shrink_to_fit();
    for child in &mut group.children {
        match child {
            GroupChild::TextBox(text_box) => shrink_blocks(&mut text_box.blocks),
            GroupChild::Group(nested) => shrink_group(nested),
            GroupChild::Picture(_) | GroupChild::Shape(_) => {}
        }
    }
}
