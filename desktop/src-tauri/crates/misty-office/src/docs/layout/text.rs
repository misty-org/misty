use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::docs::model::NodeId;
use crate::docs::model::v1::DashStyle;
use crate::docs::model::v1::{NoteId, NoteKind};

use crate::docs::layout::block::BlockFragment;
use crate::docs::layout::display::PathCommand;
use crate::docs::layout::model::ModelRange;
use crate::docs::layout::units::{Point, Rect, Size, Twip};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Deserialize, Serialize)]
#[serde(transparent)]
pub struct FontId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Glyph {
    pub id: u32,
    pub advance: Twip,
    pub cluster: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_whitespace: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct Decoration {
    #[serde(default, skip_serializing_if = "GlyphEffects::is_empty")]
    pub effects: GlyphEffects,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kerning_half_points: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ligatures: Option<crate::docs::model::v1::Ligatures>,
    pub underline: bool,
    #[serde(default, skip_serializing_if = "is_single_underline")]
    pub underline_style: crate::docs::model::v1::UnderlineStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline_color: Option<[u8; 4]>,
    pub strikethrough: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub double_strike: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emphasis: Option<crate::docs::model::v1::EmphasisMark>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<crate::docs::layout::block::ResolvedEdge>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct GlyphRun {
    pub font: FontId,
    pub size: Twip,
    #[serde(default, skip_serializing_if = "Twip::is_zero")]
    pub ascent: Twip,
    #[serde(default, skip_serializing_if = "Twip::is_zero")]
    pub descent: Twip,
    #[serde(
        default = "default_character_scale",
        skip_serializing_if = "is_default_character_scale"
    )]
    pub character_scale_percent: u16,
    pub color: [u8; 4],
    pub origin: Point,
    pub bidi_level: u8,
    pub decoration: Decoration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<[u8; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shading: Option<[u8; 4]>,
    pub glyphs: Vec<Glyph>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_marker: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<NodeId>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_leader: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum LineBreak {
    Wrap,
    Hard,
    Page,
    Column,
    ParagraphEnd,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct InlineTransform {
    #[serde(default, skip_serializing_if = "is_zero_rotation")]
    pub rotation: i32,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_h: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub flip_v: bool,
}

fn is_zero_rotation(rotation: &i32) -> bool {
    *rotation == 0
}

impl InlineTransform {
    #[must_use]
    pub const fn is_identity(&self) -> bool {
        self.rotation == 0 && !self.flip_h && !self.flip_v
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct InlineImage {
    pub media: String,
    pub origin: Point,
    pub size: Size,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<crate::docs::model::v1::CropRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u32>,
    #[serde(default, skip_serializing_if = "InlineTransform::is_identity")]
    pub transform: InlineTransform,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InlineImageSpec {
    pub media: String,
    pub index: u32,
    pub size: Size,
    pub crop: Option<crate::docs::model::v1::CropRect>,
    pub opacity: Option<u32>,
    pub transform: InlineTransform,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InlineMathSpec {
    pub index: u32,
    pub size: Size,
    pub runs: Vec<GlyphRun>,
    pub rules: Vec<InlineRule>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InlineFloatSide {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InlineFloatSpec {
    pub index: u32,
    pub side: InlineFloatSide,
    pub width: Twip,
    pub top: Twip,
    pub height: Twip,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct InlineRule {
    pub origin: Point,
    pub size: Size,
    pub color: [u8; 4],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ChartStroke {
    pub color: [u8; 4],
    pub width: Twip,
    #[serde(default = "solid_dash", skip_serializing_if = "is_solid_dash")]
    pub dash: DashStyle,
}

impl ChartStroke {
    #[must_use]
    pub const fn solid(color: [u8; 4], width: Twip) -> Self {
        Self {
            color,
            width,
            dash: DashStyle::Solid,
        }
    }
}

fn solid_dash() -> DashStyle {
    DashStyle::Solid
}

fn is_solid_dash(dash: &DashStyle) -> bool {
    *dash == DashStyle::Solid
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum ChartPrimitive {
    Rect {
        rect: Rect,
        fill: Option<[u8; 4]>,
        stroke: Option<ChartStroke>,
    },
    Line {
        from: Point,
        to: Point,
        stroke: ChartStroke,
    },
    Path {
        commands: Vec<PathCommand>,
        closed: bool,
        fill: Option<[u8; 4]>,
        stroke: Option<ChartStroke>,
    },
    Ellipse {
        rect: Rect,
        fill: Option<[u8; 4]>,
        stroke: Option<ChartStroke>,
    },
    Text {
        run: GlyphRun,
    },
    RotatedText {
        runs: Vec<GlyphRun>,
        center: Point,
        quarter_turns: i8,
    },
}

impl ChartPrimitive {
    #[must_use]
    pub fn polyline(
        points: &[Point],
        closed: bool,
        fill: Option<[u8; 4]>,
        stroke: Option<ChartStroke>,
    ) -> Self {
        let mut commands = Vec::with_capacity(points.len());
        for (index, point) in points.iter().enumerate() {
            commands.push(if index == 0 {
                PathCommand::MoveTo { point: *point }
            } else {
                PathCommand::LineTo { point: *point }
            });
        }
        Self::Path {
            commands,
            closed,
            fill,
            stroke,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct InlineChart {
    pub origin: Point,
    pub size: Size,
    pub primitives: Vec<ChartPrimitive>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Deserialize, Serialize)]
pub struct TextBoxStroke {
    pub color: [u8; 4],
    pub width: Twip,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct TextBoxContentLayout {
    pub origin: Point,
    pub clip_horizontal: bool,
    pub clip_vertical: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct InlineTextBox {
    pub origin: Point,
    pub size: Size,
    pub blocks: Vec<BlockFragment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<TextBoxStroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<[u8; 4]>,
    #[serde(default)]
    pub content_layout: TextBoxContentLayout,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Page,
    NumPages,
    Passthrough,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct FieldStyle {
    pub font: FontId,
    pub size: Twip,
    #[serde(
        default = "default_character_scale",
        skip_serializing_if = "is_default_character_scale"
    )]
    pub character_scale_percent: u16,
    pub color: [u8; 4],
    pub bold: bool,
    pub italic: bool,
    pub letter_spacing: Twip,
    pub decoration: Decoration,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct FieldMarker {
    pub kind: FieldKind,
    pub run: u32,
    pub base_x: Twip,
    pub style: FieldStyle,
    pub value: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct NoteMarker {
    pub kind: NoteKind,
    pub note: NoteId,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Line {
    pub runs: Vec<GlyphRun>,
    pub ascent: Twip,
    pub descent: Twip,
    pub height: Twip,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub clip: bool,
    pub range: ModelRange,
    pub line_break: LineBreak,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub page_break_after: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bars: Vec<Twip>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<InlineImage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldMarker>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<NoteMarker>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text_boxes: Vec<InlineTextBox>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<InlineRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tab_extents: Vec<TabExtent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub charts: Vec<InlineChart>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct TabExtent {
    pub start: Twip,
    pub end: Twip,
}

impl TabExtent {
    #[must_use]
    pub fn width(self) -> Twip {
        Twip((self.end.raw() - self.start.raw()).max(0))
    }
}

impl Line {
    pub(crate) fn translate_contents_y(&mut self, delta: Twip) {
        for run in &mut self.runs {
            run.origin.y = run.origin.y + delta;
        }
        for image in &mut self.images {
            image.origin.y = image.origin.y + delta;
        }
        for text_box in &mut self.text_boxes {
            text_box.origin.y = text_box.origin.y + delta;
        }
        for rule in &mut self.rules {
            rule.origin.y = rule.origin.y + delta;
        }
        for chart in &mut self.charts {
            chart.origin.y = chart.origin.y + delta;
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct LineLayout {
    pub lines: Vec<Line>,
}

impl LineLayout {
    #[must_use]
    pub fn height(&self) -> Twip {
        self.lines
            .iter()
            .fold(Twip::ZERO, |acc, line| acc + line.height)
    }
}

#[derive(Clone, Debug)]
pub struct StyledRun<'a> {
    pub text: Cow<'a, str>,
    pub requested_family: Option<Cow<'a, str>>,
    pub requested_family_kind: Option<crate::docs::layout::font_substitution::GenericFamily>,
    pub font: FontId,
    pub size: Twip,
    pub character_scale_percent: u16,
    pub bold: bool,
    pub italic: bool,
    pub letter_spacing: Twip,
    pub color: [u8; 4],
    pub decoration: Decoration,
    pub highlight: Option<[u8; 4]>,
    pub shading: Option<[u8; 4]>,
    pub baseline_shift: Twip,
}

const fn default_character_scale() -> u16 {
    100
}

fn is_default_character_scale(value: &u16) -> bool {
    *value == default_character_scale()
}

fn is_single_underline(value: &crate::docs::model::v1::UnderlineStyle) -> bool {
    *value == crate::docs::model::v1::UnderlineStyle::Single
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub enum TextAlignment {
    #[default]
    Start,
    End,
    Center,
    Justify,
}

#[derive(Clone, Copy, Debug)]
pub struct LineConstraints {
    pub max_width: Twip,
    pub margin_width: Twip,
    pub indent_start: Twip,
    pub rtl: bool,
    pub alignment: TextAlignment,
    pub line_height_percent: Option<u16>,
    pub line_at_least: Option<Twip>,
    pub line_exact: Option<Twip>,
    pub line_grid_pitch: Option<Twip>,
    pub first_line_indent: Twip,
}

impl Default for LineConstraints {
    fn default() -> Self {
        Self {
            max_width: Twip::ZERO,
            margin_width: Twip::ZERO,
            indent_start: Twip::ZERO,
            rtl: false,
            alignment: TextAlignment::Start,
            line_height_percent: None,
            line_at_least: None,
            line_exact: None,
            line_grid_pitch: None,
            first_line_indent: Twip::ZERO,
        }
    }
}

pub trait LineShaper {
    fn shape_paragraph(
        &self,
        runs: &[StyledRun<'_>],
        constraints: LineConstraints,
        range: ModelRange,
    ) -> LineLayout;

    fn shape_paragraph_with_inline_images(
        &self,
        runs: &[StyledRun<'_>],
        images: &[InlineImageSpec],
        constraints: LineConstraints,
        range: ModelRange,
    ) -> LineLayout {
        let mut layout = self.shape_paragraph(runs, constraints, range);
        let mut y = layout.height();
        for image in images {
            layout.lines.push(Line {
                runs: Vec::new(),
                ascent: image.size.height,
                descent: Twip::ZERO,
                height: image.size.height,
                clip: false,
                range,
                line_break: LineBreak::Wrap,
                page_break_after: false,
                bars: Vec::new(),
                images: vec![InlineImage {
                    media: image.media.clone(),
                    origin: Point::new(Twip::ZERO, y),
                    size: image.size,
                    crop: image.crop,
                    opacity: image.opacity,
                    transform: image.transform,
                }],
                fields: Vec::new(),
                notes: Vec::new(),
                text_boxes: Vec::new(),
                rules: Vec::new(),
                tab_extents: Vec::new(),
                charts: Vec::new(),
            });
            y = y + image.size.height;
        }
        layout
    }

    fn shape_paragraph_with_inline_objects(
        &self,
        runs: &[StyledRun<'_>],
        images: &[InlineImageSpec],
        floats: &[InlineFloatSpec],
        mut constraints: LineConstraints,
        range: ModelRange,
    ) -> LineLayout {
        let exclusion = floats
            .iter()
            .map(|float| float.width)
            .max()
            .unwrap_or(Twip::ZERO);
        constraints.max_width = Twip((constraints.max_width.raw() - exclusion.raw()).max(1));
        self.shape_paragraph_with_inline_images(runs, images, constraints, range)
    }

    fn shape_paragraph_with_rich_inline_objects(
        &self,
        runs: &[StyledRun<'_>],
        images: &[InlineImageSpec],
        maths: &[InlineMathSpec],
        floats: &[InlineFloatSpec],
        constraints: LineConstraints,
        range: ModelRange,
    ) -> LineLayout {
        let mut layout =
            self.shape_paragraph_with_inline_objects(runs, images, floats, constraints, range);
        let mut y = layout.height();
        for math in maths {
            let mut runs = math.runs.clone();
            let mut rules = math.rules.clone();
            for run in &mut runs {
                run.origin.y = run.origin.y + y;
            }
            for rule in &mut rules {
                rule.origin.y = rule.origin.y + y;
            }
            layout.lines.push(Line {
                runs,
                ascent: math.size.height,
                descent: Twip::ZERO,
                height: math.size.height,
                clip: false,
                range,
                line_break: LineBreak::Wrap,
                page_break_after: false,
                bars: Vec::new(),
                images: Vec::new(),
                fields: Vec::new(),
                notes: Vec::new(),
                text_boxes: Vec::new(),
                rules,
                tab_extents: Vec::new(),
                charts: Vec::new(),
            });
            y = y + math.size.height;
        }
        layout
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::layout::model::{ModelPos, ModelRange};
    use crate::docs::model::NodeId;

    fn range() -> ModelRange {
        let node = NodeId::from_parts(1, 1).unwrap();
        ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0))
    }

    #[test]
    fn line_layout_height_sums_line_heights() {
        let line = |h| Line {
            runs: Vec::new(),
            ascent: Twip(0),
            descent: Twip(0),
            height: Twip(h),
            clip: false,
            range: range(),
            line_break: LineBreak::Wrap,
            page_break_after: false,
            bars: Vec::new(),
            images: Vec::new(),
            fields: Vec::new(),
            notes: Vec::new(),
            text_boxes: Vec::new(),
            rules: Vec::new(),
            tab_extents: Vec::new(),
            charts: Vec::new(),
        };
        let layout = LineLayout {
            lines: vec![line(240), line(240), line(200)],
        };
        assert_eq!(layout.height(), Twip(680));
    }

    #[test]
    fn glyph_run_serializes() {
        let run = GlyphRun {
            is_marker: false,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip::from_points(11),
            ascent: Twip(0),
            descent: Twip(0),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::default(),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: vec![Glyph {
                id: 5,
                advance: Twip(120),
                cluster: 0,
                is_whitespace: false,
            }],
        };
        let json = serde_json::to_string(&run).unwrap();
        let back: GlyphRun = serde_json::from_str(&json).unwrap();
        assert_eq!(back.glyphs.len(), 1);
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Deserialize, Serialize)]
pub struct GlyphEffects {
    pub outline: bool,
    pub shadow: bool,
    pub emboss: bool,
    pub imprint: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub synthetic_bold: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub synthetic_oblique: bool,
}

pub const SYNTHETIC_BOLD_STROKE_EM: f32 = 1.0 / 24.0;

pub const SYNTHETIC_OBLIQUE_SHEAR: f32 = 0.25;

impl GlyphEffects {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
