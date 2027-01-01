use crate::docs::model::NodeId;
use serde::{Deserialize, Serialize};

use crate::docs::layout::page::{QUARTER_TURN, TextOrientation};
use crate::docs::layout::text::LineLayout;
use crate::docs::layout::units::Twip;
use crate::docs::layout::units::{Point, Rect, Size};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct BoxMetrics {
    pub space_before: Twip,
    pub space_after: Twip,
    pub indent_start: Twip,
    pub indent_end: Twip,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Deserialize, Serialize)]
pub enum BorderPattern {
    #[default]
    Solid,
    Double,
    Dotted,
    Dashed,
    DotDash,
    DotDotDash,
}

impl BorderPattern {
    #[must_use]
    pub fn is_solid(&self) -> bool {
        matches!(self, Self::Solid)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct ResolvedEdge {
    pub color: [u8; 4],
    pub width: Twip,
    #[serde(default, skip_serializing_if = "BorderPattern::is_solid")]
    pub pattern: BorderPattern,
}

impl ResolvedEdge {
    #[must_use]
    pub fn total_thickness(self) -> Twip {
        match self.pattern {
            BorderPattern::Double => Twip(self.width.raw().saturating_mul(3)),
            BorderPattern::Solid
            | BorderPattern::Dotted
            | BorderPattern::Dashed
            | BorderPattern::DotDash
            | BorderPattern::DotDotDash => self.width,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ResolvedBorderSegment {
    pub offset: Twip,
    pub length: Twip,
    pub edge: ResolvedEdge,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct BlockBorders {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<ResolvedEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<ResolvedEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<ResolvedEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<ResolvedEdge>,
}

impl BlockBorders {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct BlockBorderSpace {
    #[serde(
        default,
        skip_serializing_if = "crate::docs::layout::units::Twip::is_zero"
    )]
    pub top: Twip,
    #[serde(
        default,
        skip_serializing_if = "crate::docs::layout::units::Twip::is_zero"
    )]
    pub bottom: Twip,
    #[serde(
        default,
        skip_serializing_if = "crate::docs::layout::units::Twip::is_zero"
    )]
    pub start: Twip,
    #[serde(
        default,
        skip_serializing_if = "crate::docs::layout::units::Twip::is_zero"
    )]
    pub end: Twip,
}

impl BlockBorderSpace {
    #[must_use]
    pub fn is_zero(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct ParagraphDecor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shading: Option<[u8; 4]>,
    #[serde(default, skip_serializing_if = "BlockBorders::is_empty")]
    pub borders: BlockBorders,
    #[serde(default, skip_serializing_if = "BlockBorderSpace::is_zero")]
    pub space: BlockBorderSpace,
    #[serde(
        default,
        skip_serializing_if = "crate::docs::layout::units::Twip::is_zero"
    )]
    pub width: Twip,
}

impl ParagraphDecor {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.shading.is_none() && self.borders.is_empty()
    }

    #[must_use]
    pub fn band_before(&self) -> Twip {
        self.borders
            .top
            .map_or(Twip::ZERO, |edge| self.space.top + edge.width)
    }

    #[must_use]
    pub fn band_after(&self) -> Twip {
        self.borders
            .bottom
            .map_or(Twip::ZERO, |edge| self.space.bottom + edge.width)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct CellBorders {
    pub top: Option<ResolvedEdge>,
    pub start: Option<ResolvedEdge>,
    pub bottom: Option<ResolvedEdge>,
    pub end: Option<ResolvedEdge>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub top_segments: Vec<ResolvedBorderSegment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bottom_segments: Vec<ResolvedBorderSegment>,
}

impl CellBorders {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct CellContentMargins {
    pub top: Twip,
    pub start: Twip,
    pub bottom: Twip,
    pub end: Twip,
}

impl CellContentMargins {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct CellBorderReserve {
    pub top: Twip,
    pub bottom: Twip,
    pub start: Twip,
    pub end: Twip,
}

impl CellBorderReserve {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    #[must_use]
    pub fn resolve(borders: &CellBorders, last_in_table: bool) -> Self {
        let half =
            |edge: Option<ResolvedEdge>| Twip(edge.map_or(0, |e| e.total_thickness().raw()) / 2);
        Self {
            top: borders
                .top
                .map_or(Twip::ZERO, ResolvedEdge::total_thickness),
            bottom: if last_in_table {
                borders
                    .bottom
                    .map_or(Twip::ZERO, ResolvedEdge::total_thickness)
            } else {
                Twip::ZERO
            },
            start: half(borders.start),
            end: half(borders.end),
        }
    }

    #[must_use]
    pub fn total(&self) -> Twip {
        self.top + self.bottom
    }

    #[must_use]
    pub fn horizontal(&self) -> Twip {
        self.start + self.end
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct CellBoxSpacing {
    pub top: Twip,
    pub start: Twip,
    pub bottom: Twip,
    pub end: Twip,
}

impl CellBoxSpacing {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub enum CellVAlign {
    #[default]
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub enum CellVerticalMerge {
    #[default]
    None,
    Restart {
        height: Twip,
    },
    Continue,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct CellFragment {
    pub id: NodeId,
    pub grid_span: u32,
    pub x: Twip,
    pub width: Twip,
    #[serde(default, skip_serializing_if = "CellBoxSpacing::is_empty")]
    pub cell_spacing: CellBoxSpacing,
    pub blocks: Vec<BlockFragment>,
    #[serde(default, skip_serializing_if = "CellContentMargins::is_empty")]
    pub margins: CellContentMargins,
    #[serde(default, skip_serializing_if = "CellVAlign::is_top")]
    pub vertical_alignment: CellVAlign,
    #[serde(default, skip_serializing_if = "CellVerticalMerge::is_none")]
    pub vertical_merge: CellVerticalMerge,
    #[serde(default, skip_serializing_if = "CellBorders::is_empty")]
    pub borders: CellBorders,
    #[serde(default, skip_serializing_if = "CellBorderReserve::is_empty")]
    pub border_reserve: CellBorderReserve,
    #[serde(default, skip_serializing_if = "CellBorders::is_empty")]
    pub table_borders: CellBorders,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shading: Option<[u8; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<CellRotation>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CellTurn {
    Down,
    Up,
}

impl CellTurn {
    #[must_use]
    pub fn rotation(self) -> i32 {
        match self {
            Self::Down => QUARTER_TURN,
            Self::Up => 3 * QUARTER_TURN,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct CellRotation {
    pub turn: CellTurn,
    pub length: Twip,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TurnedContent {
    pub orientation: TextOrientation,
    pub frame: Rect,
    pub origin: Point,
    pub measure: Twip,
}

impl CellVAlign {
    #[must_use]
    pub fn is_top(&self) -> bool {
        matches!(self, CellVAlign::Top)
    }
}

impl CellVerticalMerge {
    #[must_use]
    pub fn is_none(&self) -> bool {
        matches!(self, CellVerticalMerge::None)
    }
}

impl CellFragment {
    #[must_use]
    pub fn box_height(&self, row_height: Twip) -> Twip {
        let height = match self.vertical_merge {
            CellVerticalMerge::Restart { height } => height,
            CellVerticalMerge::None | CellVerticalMerge::Continue => row_height,
        };
        Twip(
            height
                .raw()
                .saturating_sub(self.cell_spacing.top.raw())
                .saturating_sub(self.cell_spacing.bottom.raw())
                .max(1),
        )
    }

    #[must_use]
    pub fn content_height(&self) -> Twip {
        match self.rotation {
            Some(rotation) => rotation.length,
            None => self.stacked_height(),
        }
    }

    #[must_use]
    pub fn stacked_height(&self) -> Twip {
        self.blocks
            .iter()
            .map(BlockFragment::height)
            .fold(Twip::ZERO, |a, h| a + h)
    }

    #[must_use]
    pub fn content_width(&self) -> Twip {
        Twip(
            (self.width.raw()
                - self.margins.start.raw()
                - self.margins.end.raw()
                - self.border_reserve.start.raw()
                - self.border_reserve.end.raw())
            .max(1),
        )
    }

    #[must_use]
    pub fn turned_content(&self, cell_origin: Point) -> Option<TurnedContent> {
        let rotation = self.rotation?;
        let across = self.content_width();
        let frame = Rect::new(
            Point::new(
                cell_origin.x + self.margins.start,
                cell_origin.y + self.border_reserve.top + self.margins.top,
            ),
            Size::new(across, rotation.length.max(Twip(1))),
        );
        let orientation = TextOrientation::new(i64::from(rotation.turn.rotation()), true);
        let upright = orientation.content_box(frame);
        let slack = (across.raw() - self.stacked_height().raw()).max(0);
        let shift = match self.vertical_alignment {
            CellVAlign::Top => 0,
            CellVAlign::Center => slack / 2,
            CellVAlign::Bottom => slack,
        };
        Some(TurnedContent {
            orientation,
            frame,
            origin: Point::new(upright.origin.x, upright.origin.y + Twip(shift)),
            measure: rotation.length,
        })
    }

    #[must_use]
    pub fn occupied_height(&self) -> Twip {
        self.vertical_insets() + self.content_height()
    }

    #[must_use]
    pub fn vertical_insets(&self) -> Twip {
        self.cell_spacing.top
            + self.border_reserve.top
            + self.margins.top
            + self.margins.bottom
            + self.border_reserve.bottom
            + self.cell_spacing.bottom
    }

    #[must_use]
    pub fn content_y_offset(&self, row_height: Twip) -> Twip {
        if self.rotation.is_some() {
            return Twip(self.border_reserve.top.raw() + self.margins.top.raw());
        }
        let slack = (row_height.raw() - self.occupied_height().raw()).max(0);
        let valign = match self.vertical_alignment {
            CellVAlign::Top => 0,
            CellVAlign::Center => slack / 2,
            CellVAlign::Bottom => slack,
        };
        Twip(self.border_reserve.top.raw() + self.margins.top.raw() + valign)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct BreakControl {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub page_break_before: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub keep_next: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub keep_lines: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub widow_control: bool,
}

impl BreakControl {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum BlockFragment {
    Paragraph {
        id: NodeId,
        lines: LineLayout,
        box_metrics: BoxMetrics,
        #[serde(default, skip_serializing_if = "BreakControl::is_default")]
        break_control: BreakControl,
        #[serde(default, skip_serializing_if = "ParagraphDecor::is_empty")]
        decor: ParagraphDecor,
    },
    TableRow {
        id: NodeId,
        table: NodeId,
        cells: Vec<CellFragment>,
        height: Twip,
        can_split: bool,
        header: bool,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        merge_keep_next: bool,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        clip: bool,
    },
}

impl BlockFragment {
    #[must_use]
    pub fn paint_bytes(&self) -> usize {
        match self {
            BlockFragment::Paragraph { lines, .. } => {
                size_of_val(lines.lines.as_slice())
                    + lines
                        .lines
                        .iter()
                        .map(|line| {
                            size_of_val(line.runs.as_slice())
                                + size_of_val(line.bars.as_slice())
                                + size_of_val(line.images.as_slice())
                                + size_of_val(line.fields.as_slice())
                                + line
                                    .runs
                                    .iter()
                                    .map(|run| size_of_val(run.glyphs.as_slice()))
                                    .sum::<usize>()
                        })
                        .sum::<usize>()
            }
            BlockFragment::TableRow { cells, .. } => {
                size_of_val(cells.as_slice())
                    + cells
                        .iter()
                        .map(|cell| {
                            size_of_val(cell.blocks.as_slice())
                                + cell
                                    .blocks
                                    .iter()
                                    .map(BlockFragment::paint_bytes)
                                    .sum::<usize>()
                        })
                        .sum::<usize>()
            }
        }
    }

    #[must_use]
    pub fn height(&self) -> Twip {
        match self {
            BlockFragment::Paragraph {
                lines, box_metrics, ..
            } => box_metrics.space_before + lines.height() + box_metrics.space_after,
            BlockFragment::TableRow { height, .. } => *height,
        }
    }

    #[must_use]
    pub fn cells_content_height(cells: &[CellFragment]) -> Twip {
        cells
            .iter()
            .map(CellFragment::occupied_height)
            .max()
            .unwrap_or(Twip::ZERO)
    }

    #[must_use]
    pub fn node_id(&self) -> NodeId {
        match self {
            BlockFragment::Paragraph { id, .. } | BlockFragment::TableRow { id, .. } => *id,
        }
    }

    #[must_use]
    pub fn break_control(&self) -> BreakControl {
        match self {
            BlockFragment::Paragraph { break_control, .. } => *break_control,
            BlockFragment::TableRow {
                merge_keep_next, ..
            } => BreakControl {
                keep_next: *merge_keep_next,
                ..BreakControl::default()
            },
        }
    }

    #[must_use]
    pub fn is_vertical_merge_row(&self) -> bool {
        matches!(
            self,
            BlockFragment::TableRow {
                merge_keep_next: true,
                ..
            }
        )
    }
}
