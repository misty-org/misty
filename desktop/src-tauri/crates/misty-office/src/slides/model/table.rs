use std::collections::HashMap;

use crate::slides::model::color::{Color, xml_enum};
use crate::slides::model::d3::{Bevel, LightRig, PresetMaterial};
use crate::slides::model::effect::EffectProperties;
use crate::slides::model::fill::Fill;
use crate::slides::model::line::Line;
use crate::slides::model::presentation::Coordinate;
use crate::slides::model::text::{HorizontalOverflow, TextAnchor, TextBody, TextVertical, Written};
use crate::slides::model::theme::{OnOffStyle, StyleMatrixRef, ThemeableFont};

pub const OFFICE_TABLE_DIMENSION_LIMIT: usize = 1_000;
pub const OFFICE_ROW_HEIGHT_LIMIT: i64 = 0x3FFF_FFFF;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    pub tbl_pr: Option<Box<TableProperties>>,
    pub tbl_grid: Option<TableGrid>,
    pub rows: Vec<TableRow>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableGrid {
    pub grid_col: Vec<TableCol>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers {
    pub header: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableCol {
    pub width: Option<Written<Coordinate>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableRow {
    pub height: Option<Written<Coordinate>>,
    pub cells: Vec<TableCell>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableCell {
    pub row_span: Option<i32>,
    pub grid_span: Option<i32>,
    pub h_merge: Option<bool>,
    pub v_merge: Option<bool>,
    pub id: Option<String>,
    pub tx_body: Option<Box<TextBody>>,
    pub tc_pr: Option<Box<TableCellProperties>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableCellProperties {
    pub ln_l: Option<Box<Line>>,
    pub ln_r: Option<Box<Line>>,
    pub ln_t: Option<Box<Line>>,
    pub ln_b: Option<Box<Line>>,
    pub ln_tl_to_br: Option<Box<Line>>,
    pub ln_bl_to_tr: Option<Box<Line>>,
    pub cell3d: Option<Cell3D>,
    pub fill: Option<Fill>,
    pub headers: Option<Headers>,
    pub mar_l: Option<Written<Coordinate>>,
    pub mar_r: Option<Written<Coordinate>>,
    pub mar_t: Option<Written<Coordinate>>,
    pub mar_b: Option<Written<Coordinate>>,
    pub vert: Option<TextVertical>,
    pub anchor: Option<TextAnchor>,
    pub anchor_ctr: Option<bool>,
    pub horz_overflow: Option<HorizontalOverflow>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cell3D {
    pub prst_material: Option<PresetMaterial>,
    pub bevel: Option<Bevel>,
    pub light_rig: Option<LightRig>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableProperties {
    pub fill: Option<Fill>,
    pub effects: Option<EffectProperties>,
    pub style: Option<TableStyleChoice>,
    pub rtl: Option<bool>,
    pub first_row: Option<bool>,
    pub first_col: Option<bool>,
    pub last_row: Option<bool>,
    pub last_col: Option<bool>,
    pub band_row: Option<bool>,
    pub band_col: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableStyleChoice {
    Inline(Box<TableStyle>),
    Id(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableStyleList {
    pub def: Option<String>,
    pub tbl_style: Vec<TableStyle>,
}

impl TableStyleList {
    pub fn find(&self, id: &str) -> Option<&TableStyle> {
        self.tbl_style.iter().find(|s| {
            s.style_id
                .as_deref()
                .is_some_and(|mine| mine.eq_ignore_ascii_case(id))
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableStyle {
    pub style_id: Option<String>,
    pub style_name: Option<String>,
    pub tbl_bg: Option<TableBackgroundStyle>,
    pub whole_tbl: Option<Box<TablePartStyle>>,
    pub band1_h: Option<Box<TablePartStyle>>,
    pub band2_h: Option<Box<TablePartStyle>>,
    pub band1_v: Option<Box<TablePartStyle>>,
    pub band2_v: Option<Box<TablePartStyle>>,
    pub last_col: Option<Box<TablePartStyle>>,
    pub first_col: Option<Box<TablePartStyle>>,
    pub last_row: Option<Box<TablePartStyle>>,
    pub se_cell: Option<Box<TablePartStyle>>,
    pub sw_cell: Option<Box<TablePartStyle>>,
    pub first_row: Option<Box<TablePartStyle>>,
    pub ne_cell: Option<Box<TablePartStyle>>,
    pub nw_cell: Option<Box<TablePartStyle>>,
}

xml_enum! {
    TablePartKind {
        WholeTable = "wholeTbl",
        Band1Horizontal = "band1H",
        Band2Horizontal = "band2H",
        Band1Vertical = "band1V",
        Band2Vertical = "band2V",
        LastColumn = "lastCol",
        FirstColumn = "firstCol",
        LastRow = "lastRow",
        SouthEastCell = "seCell",
        SouthWestCell = "swCell",
        FirstRow = "firstRow",
        NorthEastCell = "neCell",
        NorthWestCell = "nwCell",
    }
}

impl TableStyle {
    pub fn part(&self, kind: TablePartKind) -> Option<&TablePartStyle> {
        self.slot(kind).as_deref()
    }

    pub fn slot(&self, kind: TablePartKind) -> &Option<Box<TablePartStyle>> {
        match kind {
            TablePartKind::WholeTable => &self.whole_tbl,
            TablePartKind::Band1Horizontal => &self.band1_h,
            TablePartKind::Band2Horizontal => &self.band2_h,
            TablePartKind::Band1Vertical => &self.band1_v,
            TablePartKind::Band2Vertical => &self.band2_v,
            TablePartKind::LastColumn => &self.last_col,
            TablePartKind::FirstColumn => &self.first_col,
            TablePartKind::LastRow => &self.last_row,
            TablePartKind::SouthEastCell => &self.se_cell,
            TablePartKind::SouthWestCell => &self.sw_cell,
            TablePartKind::FirstRow => &self.first_row,
            TablePartKind::NorthEastCell => &self.ne_cell,
            TablePartKind::NorthWestCell => &self.nw_cell,
        }
    }

    pub fn slot_mut(&mut self, kind: TablePartKind) -> &mut Option<Box<TablePartStyle>> {
        match kind {
            TablePartKind::WholeTable => &mut self.whole_tbl,
            TablePartKind::Band1Horizontal => &mut self.band1_h,
            TablePartKind::Band2Horizontal => &mut self.band2_h,
            TablePartKind::Band1Vertical => &mut self.band1_v,
            TablePartKind::Band2Vertical => &mut self.band2_v,
            TablePartKind::LastColumn => &mut self.last_col,
            TablePartKind::FirstColumn => &mut self.first_col,
            TablePartKind::LastRow => &mut self.last_row,
            TablePartKind::SouthEastCell => &mut self.se_cell,
            TablePartKind::SouthWestCell => &mut self.sw_cell,
            TablePartKind::FirstRow => &mut self.first_row,
            TablePartKind::NorthEastCell => &mut self.ne_cell,
            TablePartKind::NorthWestCell => &mut self.nw_cell,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableBackgroundStyle {
    pub fill: Option<TableStyleFill>,
    pub effect: Option<TableStyleEffect>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableStyleFill {
    Inline(Fill),
    Ref(StyleMatrixRef),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableStyleEffect {
    Inline(EffectProperties),
    Ref(StyleMatrixRef),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TablePartStyle {
    pub tc_tx_style: Option<TableStyleTextStyle>,
    pub tc_style: Option<TableStyleCellStyle>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableStyleTextStyle {
    pub bold: Option<OnOffStyle>,
    pub italic: Option<OnOffStyle>,
    pub font: Option<ThemeableFont>,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableStyleCellStyle {
    pub tc_bdr: Option<TableCellBorderStyle>,
    pub fill: Option<TableStyleFill>,
    pub cell3d: Option<Cell3D>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableCellBorderStyle {
    pub left: Option<TableBorder>,
    pub right: Option<TableBorder>,
    pub top: Option<TableBorder>,
    pub bottom: Option<TableBorder>,
    pub inside_h: Option<TableBorder>,
    pub inside_v: Option<TableBorder>,
    pub tl2br: Option<TableBorder>,
    pub tr2bl: Option<TableBorder>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum TableBorder {
    #[default]
    Empty,
    Line(Box<Line>),
    Ref(StyleMatrixRef),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableMerge {
    pub row: usize,
    pub column: usize,
    pub rows: usize,
    pub columns: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeFault {
    Overlap { row: usize, column: usize },
    NoOrigin { row: usize, column: usize },
    SpansDisagree { row: usize, column: usize },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergeMap {
    pub merges: Vec<TableMerge>,
    pub faults: Vec<MergeFault>,
    pub origins: HashMap<(usize, usize), (usize, usize)>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Cover {
    until_row: usize,
    origin_row: usize,
    origin_column: usize,
    rows: usize,
    columns: usize,
}

fn span(value: Option<i32>) -> usize {
    value
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(1)
        .max(1)
}

impl Table {
    pub fn column_count(&self) -> usize {
        self.tbl_grid.as_ref().map_or(0, |g| g.grid_col.len())
    }

    pub fn merges(&self) -> MergeMap {
        let columns = self.column_count();
        let rows = self.rows.len();
        let mut map = MergeMap::default();
        let mut covers = vec![Cover::default(); columns];
        for (row, tr) in self.rows.iter().enumerate() {
            let mut across: Option<(usize, Cover)> = None;
            for (column, cell) in tr.cells.iter().enumerate() {
                let Some(slot) = covers.get_mut(column) else {
                    continue;
                };
                let horizontal = across.filter(|(end, _)| column < *end).map(|(_, c)| c);
                let vertical = (row < slot.until_row).then_some(*slot);
                let flagged_h = cell.h_merge == Some(true);
                let flagged_v = cell.v_merge == Some(true);
                if let Some(cover) = vertical {
                    let first_col = column == cover.origin_column;
                    if !flagged_v || flagged_h == first_col {
                        map.faults.push(MergeFault::Overlap { row, column });
                    }
                    let wide = if first_col { cover.columns } else { 1 };
                    if span(cell.grid_span) != wide || span(cell.row_span) != 1 {
                        map.faults.push(MergeFault::SpansDisagree { row, column });
                    }
                    map.origins
                        .insert((row, column), (cover.origin_row, cover.origin_column));
                    continue;
                }
                if let Some(cover) = horizontal {
                    if !flagged_h || flagged_v {
                        map.faults.push(MergeFault::Overlap { row, column });
                    }
                    if span(cell.row_span) != cover.rows || span(cell.grid_span) != 1 {
                        map.faults.push(MergeFault::SpansDisagree { row, column });
                    }
                    map.origins
                        .insert((row, column), (cover.origin_row, cover.origin_column));
                    *slot = cover;
                    continue;
                }
                if flagged_h || flagged_v {
                    map.faults.push(MergeFault::NoOrigin { row, column });
                    continue;
                }
                let (down, wide) = (span(cell.row_span), span(cell.grid_span));
                if down == 1 && wide == 1 {
                    continue;
                }
                let down = down.min(rows.saturating_sub(row)).max(1);
                let wide = wide.min(columns.saturating_sub(column)).max(1);
                map.merges.push(TableMerge {
                    row,
                    column,
                    rows: down,
                    columns: wide,
                });
                let cover = Cover {
                    until_row: row.saturating_add(down),
                    origin_row: row,
                    origin_column: column,
                    rows: down,
                    columns: wide,
                };
                *slot = cover;
                across = Some((column.saturating_add(wide), cover));
            }
        }
        map
    }
}
