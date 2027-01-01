mod axis;
mod cell_text;
pub mod chart;
pub mod chart_data;
pub mod conditional;
mod display;
mod geometry;
mod numfmt;
pub mod print;
pub mod table_style;

pub use crate::fonts::substitution::{
    BundledFamily, PICKER_FAMILIES, Substitute, SubstituteKind, css_stack, css_stack_for,
    substitute,
};
pub use axis::Axis;
pub use cell_text::{CellText, Tile, Upright, layout_tile};
pub use display::{Align, BorderLine, DisplayList, PaintItem, Point, Rect};
pub use geometry::{DEFAULT_COL_WIDTH, DEFAULT_ROW_HEIGHT, GridGeometry};
pub use numfmt::{
    adjust_format_decimals, format_general, format_general_fit, format_number, format_number_1904,
    format_number_colored, format_text,
};

use crate::sheets::model::{
    BorderEdge, Borders, Cell, CellRange, CellRef, CellValue, Emu, Sheet, Style, Workbook,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleRange {
    pub rows: (u32, u32),
    pub cols: (u32, u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Freeze {
    pub rows: u32,
    pub cols: u32,
}

impl Freeze {
    #[must_use]
    pub fn is_none(&self) -> bool {
        self.rows == 0 && self.cols == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pane {
    pub viewport: Viewport,
    pub origin: (i64, i64),
}

#[must_use]
pub fn panes(geometry: &GridGeometry, viewport: &Viewport, freeze: Freeze) -> Vec<Pane> {
    let width = viewport.width.max(0);
    let height = viewport.height.max(0);

    let frozen_w = geometry.columns.offset(freeze.cols).clamp(0, width);
    let frozen_h = geometry.rows.offset(freeze.rows).clamp(0, height);

    let scroll_x = if freeze.cols > 0 {
        viewport.x.max(geometry.columns.offset(freeze.cols))
    } else {
        viewport.x
    };
    let scroll_y = if freeze.rows > 0 {
        viewport.y.max(geometry.rows.offset(freeze.rows))
    } else {
        viewport.y
    };

    let mut out = Vec::with_capacity(4);
    let mut push = |x: i64, y: i64, origin: (i64, i64), w: i64, h: i64| {
        if w > 0 && h > 0 {
            out.push(Pane {
                viewport: Viewport {
                    x,
                    y,
                    width: w,
                    height: h,
                },
                origin,
            });
        }
    };

    let body_w = width - frozen_w;
    let body_h = height - frozen_h;
    push(0, 0, (0, 0), frozen_w, frozen_h);
    push(scroll_x, 0, (frozen_w, 0), body_w, frozen_h);
    push(0, scroll_y, (0, frozen_h), frozen_w, body_h);
    push(scroll_x, scroll_y, (frozen_w, frozen_h), body_w, body_h);
    out
}

pub fn visible_range(geometry: &GridGeometry, viewport: &Viewport) -> VisibleRange {
    let first_col = geometry.columns.line_at(viewport.x);
    let last_col = geometry.columns.line_at(viewport.x + viewport.width.max(0));
    let first_row = geometry.rows.line_at(viewport.y);
    let last_row = geometry.rows.line_at(viewport.y + viewport.height.max(0));
    VisibleRange {
        rows: (first_row, last_row),
        cols: (first_col, last_col),
    }
}

pub fn layout_viewport(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    viewport: &Viewport,
) -> DisplayList {
    layout_viewport_with(
        workbook,
        sheet_index,
        geometry,
        viewport,
        &conditional::NoExpressions,
    )
}

pub fn layout_viewport_with(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    viewport: &Viewport,
    exprs: &dyn conditional::CfExpressions,
) -> DisplayList {
    let range = visible_range(geometry, viewport);
    layout_range(workbook, sheet_index, geometry, range, exprs)
}

pub fn layout_full(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
) -> DisplayList {
    layout_full_with(workbook, sheet_index, geometry, &conditional::NoExpressions)
}

pub fn layout_full_with(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    exprs: &dyn conditional::CfExpressions,
) -> DisplayList {
    let range = VisibleRange {
        rows: (0, u32::MAX),
        cols: (0, u32::MAX),
    };
    layout_range(workbook, sheet_index, geometry, range, exprs)
}

pub fn layout_range(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    range: VisibleRange,
    exprs: &dyn conditional::CfExpressions,
) -> DisplayList {
    let mut list = DisplayList::new();
    let Some(sheet) = workbook.sheets.get(sheet_index) else {
        return list;
    };
    let effects = Effects::new(workbook, sheet, exprs);
    layout_cells(&mut list, workbook, sheet, geometry, range, &effects);
    layout_drawings(&mut list, workbook, sheet_index, sheet, geometry, range);
    list
}

struct Effects<'a> {
    workbook: &'a Workbook,
    sheet: &'a Sheet,
    stats: Vec<conditional::RangeStats>,
    order: Vec<usize>,
    exprs: &'a dyn conditional::CfExpressions,
}

impl<'a> Effects<'a> {
    fn new(
        workbook: &'a Workbook,
        sheet: &'a Sheet,
        exprs: &'a dyn conditional::CfExpressions,
    ) -> Self {
        let (stats, order) = if sheet.conditional_formats.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            (
                sheet
                    .conditional_formats
                    .iter()
                    .map(|cf| conditional::range_stats(workbook, sheet, cf))
                    .collect(),
                conditional::priority_order(sheet),
            )
        };
        Self {
            workbook,
            sheet,
            stats,
            order,
            exprs,
        }
    }

    fn at(&self, at: CellRef, cell: &Cell) -> conditional::CellEffect {
        if self.order.is_empty() {
            return conditional::CellEffect::default();
        }
        conditional::effect_for(
            self.sheet,
            &self.stats,
            &self.order,
            at.row,
            at.col,
            &cell.value,
            &display_text(self.workbook, cell),
            self.exprs,
        )
    }
}

/// Emit the cells of `range`, merged ones first.
fn layout_cells(
    list: &mut DisplayList,
    workbook: &Workbook,
    sheet: &Sheet,
    geometry: &GridGeometry,
    range: VisibleRange,
    effects: &Effects<'_>,
) {
    let merged = visible_merges(sheet, range);

    for merge in &merged {
        let rect = merge_rect(geometry, merge);
        let cell = sheet.cells.get(merge.start);
        let merged_fill = cell
            .map(|c| effects.at(merge.start, c))
            .and_then(|e| e.fill)
            .or_else(|| {
                cell.and_then(|c| c.style)
                    .and_then(|id| workbook.styles.get(id))
                    .and_then(|s| s.fill_color.clone())
            });
        list.items.push(PaintItem::MergedRegion {
            rect,
            fill: merged_fill,
        });
        if let Some(cell) = cell {
            let effect = effects.at(merge.start, cell);
            push_cell(
                list,
                workbook,
                cell,
                rect,
                Background::AlreadyPainted,
                &effect,
            );
        }
    }

    for (at, cell) in sheet.cells.row_band(range.rows.0, range.rows.1) {
        if at.col < range.cols.0 || at.col > range.cols.1 {
            continue;
        }
        if merged.iter().any(|m| covers(m, at)) {
            continue;
        }
        let rect = Rect {
            x: geometry.columns.offset(at.col),
            y: geometry.rows.offset(at.row),
            w: geometry.columns.size(at.col),
            h: geometry.rows.size(at.row),
        };
        let effect = effects.at(at, cell);
        push_cell(list, workbook, cell, rect, Background::Paint, &effect);
    }
}

/// Emit the pictures and charts over `range`.
fn layout_drawings(
    list: &mut DisplayList,
    workbook: &Workbook,
    sheet_index: usize,
    sheet: &Sheet,
    geometry: &GridGeometry,
    range: VisibleRange,
) {
    push_images(list, sheet, geometry, range);
    push_charts(list, workbook, sheet_index, sheet, geometry, range);
}

const EMU_PER_TWIP: i64 = 635;

fn emu_to_twips(emu: i64) -> i64 {
    emu / EMU_PER_TWIP
}

fn frame_rect(geometry: &GridGeometry, anchor: &CellRange, from: Emu, to: Emu) -> Rect {
    let x = geometry
        .columns
        .offset(anchor.start.col)
        .saturating_add(emu_to_twips(from.x));
    let y = geometry
        .rows
        .offset(anchor.start.row)
        .saturating_add(emu_to_twips(from.y));
    let right = geometry
        .columns
        .offset(anchor.end.col.saturating_add(1))
        .saturating_add(emu_to_twips(to.x));
    let bottom = geometry
        .rows
        .offset(anchor.end.row.saturating_add(1))
        .saturating_add(emu_to_twips(to.y));
    Rect {
        x,
        y,
        w: right.saturating_sub(x).max(0),
        h: bottom.saturating_sub(y).max(0),
    }
}

fn push_images(
    list: &mut DisplayList,
    sheet: &Sheet,
    geometry: &GridGeometry,
    range: VisibleRange,
) {
    if sheet.images.is_empty() {
        return;
    }
    let win_x0 = geometry.columns.offset(range.cols.0);
    let win_x1 = geometry.columns.offset(range.cols.1.saturating_add(1));
    let win_y0 = geometry.rows.offset(range.rows.0);
    let win_y1 = geometry.rows.offset(range.rows.1.saturating_add(1));

    for image in &sheet.images {
        let rect = match image.extent {
            Some(ext) => Rect {
                x: geometry
                    .columns
                    .offset(image.anchor.start.col)
                    .saturating_add(emu_to_twips(image.from_offset.x)),
                y: geometry
                    .rows
                    .offset(image.anchor.start.row)
                    .saturating_add(emu_to_twips(image.from_offset.y)),
                w: emu_to_twips(ext.x).max(0),
                h: emu_to_twips(ext.y).max(0),
            },
            None => frame_rect(geometry, &image.anchor, image.from_offset, image.to_offset),
        };
        if rect.w == 0 || rect.h == 0 {
            continue;
        }
        let intersects = rect.x < win_x1
            && rect.x.saturating_add(rect.w) > win_x0
            && rect.y < win_y1
            && rect.y.saturating_add(rect.h) > win_y0;
        if !intersects {
            continue;
        }
        list.items.push(PaintItem::Image {
            rect,
            part: image.part.clone(),
        });
    }
}

fn push_charts(
    list: &mut DisplayList,
    workbook: &Workbook,
    sheet_index: usize,
    sheet: &Sheet,
    geometry: &GridGeometry,
    range: VisibleRange,
) {
    if sheet.charts.is_empty() {
        return;
    }
    let win_x0 = geometry.columns.offset(range.cols.0);
    let win_x1 = geometry.columns.offset(range.cols.1.saturating_add(1));
    let win_y0 = geometry.rows.offset(range.rows.0);
    let win_y1 = geometry.rows.offset(range.rows.1.saturating_add(1));

    for chart in &sheet.charts {
        let rect = frame_rect(geometry, &chart.anchor, chart.from_offset, chart.to_offset);
        if rect.w == 0 || rect.h == 0 {
            continue;
        }
        let intersects = rect.x < win_x1
            && rect.x.saturating_add(rect.w) > win_x0
            && rect.y < win_y1
            && rect.y.saturating_add(rect.h) > win_y0;
        if !intersects {
            continue;
        }
        chart::push_chart(list, workbook, sheet_index, chart, rect);
    }
}

fn covers(merge: &CellRange, at: CellRef) -> bool {
    at.row >= merge.start.row
        && at.row <= merge.end.row
        && at.col >= merge.start.col
        && at.col <= merge.end.col
}

fn merge_rect(geometry: &GridGeometry, merge: &CellRange) -> Rect {
    let x = geometry.columns.offset(merge.start.col);
    let y = geometry.rows.offset(merge.start.row);
    Rect {
        x,
        y,
        w: geometry.columns.offset(merge.end.col.saturating_add(1)) - x,
        h: geometry.rows.offset(merge.end.row.saturating_add(1)) - y,
    }
}

fn visible_merges(sheet: &Sheet, range: VisibleRange) -> Vec<CellRange> {
    let mut out: Vec<CellRange> = sheet
        .merges
        .iter()
        .filter(|m| {
            m.start.row <= range.rows.1
                && m.end.row >= range.rows.0
                && m.start.col <= range.cols.1
                && m.end.col >= range.cols.0
        })
        .copied()
        .collect();
    out.sort_by_key(|m| (m.start.row, m.start.col, m.end.row, m.end.col));
    out.dedup();
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Background {
    Paint,
    AlreadyPainted,
}

fn push_cell(
    list: &mut DisplayList,
    workbook: &Workbook,
    cell: &Cell,
    rect: Rect,
    background: Background,
    effect: &conditional::CellEffect,
) {
    let style = cell.style.and_then(|id| workbook.styles.get(id));

    if background == Background::Paint
        && let Some(fill) = effect
            .fill
            .clone()
            .or_else(|| style.and_then(|s| s.fill_color.clone()))
    {
        list.items.push(PaintItem::CellBackground {
            rect,
            fill: Some(fill),
        });
    }

    if let Some((fraction, color)) = &effect.data_bar {
        list.items.push(PaintItem::DataBar {
            rect,
            fraction: *fraction,
            color: color.clone(),
        });
    }

    let content = display_text(workbook, cell);
    if !content.is_empty() {
        let font_name = style
            .and_then(|s| s.font_name.clone())
            .or_else(|| workbook.default_font_name.clone());
        let font_pt = style
            .and_then(|s| s.font_size_hp)
            .or(workbook.default_font_size_hp)
            .map(|hp| hp as f32 / 2.0);
        list.items.push(PaintItem::Text {
            rect,
            content,
            align: align_for(&cell.value),
            color: effect
                .font_color
                .clone()
                .or_else(|| style.and_then(|s| s.font_color.clone())),
            bold: effect.bold || style.is_some_and(|s| s.bold),
            italic: style.is_some_and(|s| s.italic),
            font_name,
            font_pt,
        });
    }

    if let Some(border) = style.and_then(|s| border_item(rect, s)) {
        list.items.push(border);
    }
}

fn border_item(rect: Rect, style: &Style) -> Option<PaintItem> {
    let borders: &Borders = style.border.as_ref()?;
    if borders.is_empty() {
        return None;
    }
    Some(PaintItem::CellBorder {
        rect,
        left: borders.left.as_ref().map(border_line),
        right: borders.right.as_ref().map(border_line),
        top: borders.top.as_ref().map(border_line),
        bottom: borders.bottom.as_ref().map(border_line),
    })
}

fn border_line(edge: &BorderEdge) -> BorderLine {
    BorderLine {
        width: border_width(&edge.style),
        color: edge.color.clone(),
    }
}

#[must_use]
pub fn border_width(token: &str) -> u32 {
    match token {
        "hair" | "thin" | "dashed" | "dotted" | "dashDot" | "dashDotDot" => 1,
        "medium" | "mediumDashed" | "mediumDashDot" | "mediumDashDotDot" | "slantDashDot" => 2,
        "thick" | "double" => 3,
        _ => 1,
    }
}

fn align_for(value: &CellValue) -> Align {
    match value {
        CellValue::Number(_) | CellValue::Bool(_) | CellValue::Error(_) => Align::Right,
        _ => Align::Left,
    }
}

#[must_use]
pub fn display_color(workbook: &Workbook, cell: &Cell) -> Option<&'static str> {
    let CellValue::Number(n) = &cell.value else {
        return None;
    };
    numfmt::format_number_colored(*n, cell_number_format(workbook, cell)?).1
}

pub fn display_text(workbook: &Workbook, cell: &Cell) -> String {
    match &cell.value {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => match cell_number_format(workbook, cell) {
            Some(code) if workbook.date1904 => numfmt::format_number_1904(*n, code),
            Some(code) => format_number(*n, code),
            None => format_general(*n),
        },
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        CellValue::Error(e) => e.to_string(),
        CellValue::SharedString(id) | CellValue::InlineString(id) => {
            let text = workbook.strings.get(*id).unwrap_or_default().to_owned();
            match cell_number_format(workbook, cell) {
                Some(code) => numfmt::format_text(&text, code).unwrap_or(text),
                None => text,
            }
        }
    }
}

pub fn cell_number_format<'a>(workbook: &'a Workbook, cell: &Cell) -> Option<&'a str> {
    let style = workbook.styles.get(cell.style?)?;
    style.number_format.as_deref()
}

#[cfg(test)]
mod tests;
