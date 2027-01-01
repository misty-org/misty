use serde::{Deserialize, Serialize};

use super::{Alignment, BlockNode, MarkRevision, PropChange, RgbColor, StyleId, ThemeColor};
use crate::docs::model::NodeId;

pub const MAX_TABLE_DEPTH: u32 = 32;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WidthType {
    #[default]
    Dxa,
    Pct,
    Auto,
    Nil,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableWidth {
    pub value: i32,
    pub width_type: WidthType,
}

impl TableWidth {
    #[must_use]
    pub fn dxa(twips: i32) -> Self {
        Self {
            value: twips,
            width_type: WidthType::Dxa,
        }
    }

    #[must_use]
    pub fn pct(fiftieths: i32) -> Self {
        Self {
            value: fiftieths,
            width_type: WidthType::Pct,
        }
    }

    #[must_use]
    pub fn dxa_twips(&self) -> Option<i32> {
        (self.width_type == WidthType::Dxa).then_some(self.value)
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self.width_type {
            WidthType::Dxa => (0..=31_680).contains(&self.value),
            WidthType::Pct => (0..=5_000).contains(&self.value),
            WidthType::Auto | WidthType::Nil => self.value == 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GridColumn {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_twips: Option<i32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerticalMerge {
    Restart,
    Continue,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Shading {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<RgbColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_fill: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fill_none: bool,
}

impl Shading {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fill.is_none() && self.theme_fill.is_none() && !self.fill_none
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BorderEdge {
    pub style: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_eighth_points: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<RgbColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_color: Option<ThemeColor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_points: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableBorders {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottom: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside_h: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside_v: Option<BorderEdge>,
}

impl TableBorders {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CellMargins {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottom_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_twips: Option<i32>,
}

impl CellMargins {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TableLayout {
    Fixed,
    Autofit,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TableOverlap {
    Never,
    Overlap,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TableAnchor {
    Text,
    Margin,
    Page,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TableXAlign {
    Left,
    Center,
    Right,
    Inside,
    Outside,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TableYAlign {
    Inline,
    Top,
    Center,
    Bottom,
    Inside,
    Outside,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableFloatPosition {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horz_anchor: Option<TableAnchor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vert_anchor: Option<TableAnchor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tbl_px_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tbl_py_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x_spec: Option<TableXAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y_spec: Option<TableYAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_from_text_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right_from_text_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_from_text_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottom_from_text_twips: Option<i32>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableLook {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_row: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last_row: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_column: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last_column: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_h_band: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_v_band: bool,
}

impl TableLook {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CnfStyle {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_row: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last_row: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_column: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last_column: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub odd_v_band: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub even_v_band: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub odd_h_band: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub even_h_band: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_row_first_column: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_row_last_column: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last_row_first_column: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last_row_last_column: bool,
}

impl CnfStyle {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableProperties {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_ref: Option<StyleId>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tbl_bidi_visual: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_band_size: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub col_band_size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alignment: Option<Alignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<TableWidth>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<TableLayout>,
    #[serde(default, skip_serializing_if = "TableLook::is_empty")]
    pub look: TableLook,
    #[serde(default, skip_serializing_if = "Shading::is_empty")]
    pub shading: Shading,
    #[serde(default, skip_serializing_if = "TableBorders::is_empty")]
    pub borders: TableBorders,
    #[serde(default, skip_serializing_if = "CellMargins::is_empty")]
    pub cell_margins: CellMargins,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_spacing_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlap: Option<TableOverlap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_position: Option<TableFloatPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prop_change: Option<PropChange<TableProperties>>,
}

impl TableProperties {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HeightRule {
    Auto,
    AtLeast,
    Exact,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RowHeight {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_twips: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<HeightRule>,
}

impl RowHeight {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableRowProperties {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditional_format: Option<CnfStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_before: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_after: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w_before: Option<TableWidth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w_after: Option<TableWidth>,
    #[serde(default, skip_serializing_if = "RowHeight::is_empty")]
    pub height: RowHeight,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cant_split: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub header: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alignment: Option<Alignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_spacing_twips: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_revision: Option<MarkRevision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prop_change: Option<PropChange<TableRowProperties>>,
}

impl TableRowProperties {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CellVerticalAlignment {
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TextDirection {
    LrTb,
    TbRl,
    BtLr,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CellMergeAnnotation {
    Cont,
    Rest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CellMergeRevision {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vmerge: Option<CellMergeAnnotation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vmerge_orig: Option<CellMergeAnnotation>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableCellProperties {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditional_format: Option<CnfStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_span: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_merge: Option<VerticalMerge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<TableWidth>,
    #[serde(default, skip_serializing_if = "Shading::is_empty")]
    pub shading: Shading,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_alignment: Option<CellVerticalAlignment>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_wrap: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_direction: Option<TextDirection>,
    #[serde(default, skip_serializing_if = "TableBorders::is_empty")]
    pub borders: TableBorders,
    #[serde(default, skip_serializing_if = "CellMargins::is_empty")]
    pub margins: CellMargins,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fit_text: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_mark: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell_revision: Option<MarkRevision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell_merge: Option<CellMergeRevision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prop_change: Option<PropChange<TableCellProperties>>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableCell {
    pub id: NodeId,
    pub properties: TableCellProperties,
    pub blocks: Vec<BlockNode>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableRow {
    pub id: NodeId,
    #[serde(default, skip_serializing_if = "TableRowProperties::is_empty")]
    pub properties: TableRowProperties,
    pub cells: Vec<TableCell>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Table {
    pub id: NodeId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grid: Vec<GridColumn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_change: Option<PropChange<Vec<GridColumn>>>,
    #[serde(default, skip_serializing_if = "TableProperties::is_empty")]
    pub properties: TableProperties,
    pub rows: Vec<TableRow>,
}
