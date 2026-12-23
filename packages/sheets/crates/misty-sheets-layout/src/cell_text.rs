//! One tile of a sheet, with each cell's text laid out the way its style asks.
//!
//! The shared [`DisplayList`] carries a cell's text as one line in the cell's
//! rectangle, because the desktop grid paints its own text and only needs the
//! list for exports. A host whose *grid* is these pictures needs the rest of the
//! style too: alignment, wrapping, the empty neighbours a long line may run
//! into, and rotation. [`layout_tile`] resolves those here, where the model is,
//! and leaves the measuring to the backend, where the fonts are.

use misty_sheets_model::{Cell, CellRef, CellValue, HAlign, Sheet, Style, VAlign, Workbook};

use crate::{
    Align, DisplayList, Effects, GridGeometry, PaintItem, Rect, Viewport, align_for,
    cell_number_format, conditional, covers, display_color, display_text, layout_cells,
    layout_drawings, merge_rect, visible_merges, visible_range,
};

/// One indent level, in twips: three spaces of the default font.
const INDENT: i64 = 135;
/// How many neighbours a long line is followed across.
const REACH: u32 = 256;

/// Where a cell's text sits between its top and bottom edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upright {
    /// Against the top edge.
    Top,
    /// Halfway.
    Middle,
    /// Against the bottom edge, which is where a cell puts it unless told.
    Bottom,
}

/// A cell's text and everything its style says about setting it.
#[derive(Debug, Clone, PartialEq)]
pub struct CellText {
    /// The cell, or the whole merged range.
    pub rect: Rect,
    /// How far the text may be seen: the cell and any empty neighbours it can
    /// run into.
    pub clip: Rect,
    /// What the cell shows.
    pub content: String,
    /// Whether it is a number, which never runs out of its cell.
    pub number: bool,
    /// The value, for a number in General: it is rounded to fit its cell.
    pub general: Option<f64>,
    /// Horizontal alignment.
    pub align: Align,
    /// Vertical alignment.
    pub upright: Upright,
    /// Break the text into lines the width of the cell.
    pub wrap: bool,
    /// Make the text smaller until it fits.
    pub shrink: bool,
    /// Extra room at the side the text starts from, in twips.
    pub indent: i64,
    /// Rotation, in the encoding of [`Style::rotation`].
    pub rotation: u16,
    /// Underlined, in any of the four ways.
    pub underline: bool,
    /// Struck through.
    pub strike: bool,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Colour as `RRGGBB`; black when unset.
    pub color: Option<String>,
    /// Font family; the backend's default when unset.
    pub font_name: Option<String>,
    /// Font size in points; the backend's default when unset.
    pub font_pt: Option<f32>,
}

/// What one tile paints, bottom layer first.
#[derive(Debug, Clone, Default)]
pub struct Tile {
    /// Fills, data bars and borders.
    pub ground: DisplayList,
    /// The text of every cell that can be seen in the tile, including one whose
    /// own cell lies outside it.
    pub texts: Vec<CellText>,
    /// Pictures and charts.
    pub drawings: DisplayList,
}

/// Lay out the part of a sheet under `viewport`.
pub fn layout_tile(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    viewport: &Viewport,
    exprs: &dyn conditional::CfExpressions,
) -> Tile {
    let mut tile = Tile::default();
    let Some(sheet) = workbook.sheets.get(sheet_index) else {
        return tile;
    };
    let range = visible_range(geometry, viewport);
    let effects = Effects::new(workbook, sheet, exprs);
    layout_cells(&mut tile.ground, workbook, sheet, geometry, range, &effects);
    tile.ground
        .items
        .retain(|item| !matches!(item, PaintItem::Text { .. }));
    layout_drawings(
        &mut tile.drawings,
        workbook,
        sheet_index,
        sheet,
        geometry,
        range,
    );

    // Merges anywhere along these rows, since one past the edge still stops a
    // line that would otherwise run into it.
    let merges = visible_merges(
        sheet,
        crate::VisibleRange {
            rows: range.rows,
            cols: (0, u32::MAX),
        },
    );
    let (left, right) = (viewport.x, viewport.x + viewport.width);
    let seen = |rect: &Rect| rect.x < right && rect.x + rect.w > left && rect.h > 0 && rect.w > 0;

    for merge in &merges {
        let rect = merge_rect(geometry, merge);
        let Some(cell) = sheet.cells.get(merge.start).filter(|_| seen(&rect)) else {
            continue;
        };
        tile.texts.extend(text_of(
            workbook,
            cell,
            rect,
            &effects.at(merge.start, cell),
        ));
    }

    let empty = |at: CellRef| {
        !merges.iter().any(|merge| covers(merge, at)) && sheet.cells.get(at).is_none_or(is_blank)
    };
    for (at, cell) in sheet.cells.row_band(range.rows.0, range.rows.1) {
        if is_blank(cell) || merges.iter().any(|merge| covers(merge, at)) {
            continue;
        }
        let mut rect = Rect {
            x: geometry.columns.offset(at.col),
            y: geometry.rows.offset(at.row),
            w: geometry.columns.size(at.col),
            h: geometry.rows.size(at.row),
        };
        if rect.w == 0 || rect.h == 0 {
            continue;
        }
        let style = cell.style.and_then(|id| workbook.styles.get(id));
        if style.and_then(|s| s.align) == Some(HAlign::CenterContinuous) {
            rect.w += continued(workbook, sheet, geometry, at, &empty);
        }
        let runs = is_words(cell) && style.is_none_or(may_run);
        // Longer than the text can be, so a cell that cannot reach the tile is
        // left without being measured.
        let need = if runs {
            longest(workbook, cell, style)
        } else {
            0
        };
        if !seen(&Rect {
            x: rect.x - need,
            w: rect.w + 2 * need,
            ..rect
        }) {
            continue;
        }
        let Some(mut text) = text_of(workbook, cell, rect, &effects.at(at, cell)) else {
            continue;
        };
        if runs {
            let spare = (need - rect.w).max(0);
            let (before, after) = match text.align {
                Align::Left => (0, spare),
                Align::Right => (spare, 0),
                Align::Center => (spare, spare),
            };
            let run = |columns: &mut dyn Iterator<Item = u32>, wanted: i64| {
                let mut room = 0;
                for col in columns {
                    if room >= wanted || !empty(CellRef::new(at.row, col)) {
                        break;
                    }
                    room += geometry.columns.size(col);
                }
                room
            };
            let first = at.col.saturating_sub(REACH);
            let last = at.col.saturating_add(REACH);
            let before = run(&mut (first..at.col).rev(), before);
            let after = run(&mut (at.col + 1..=last), after);
            text.clip.x -= before;
            text.clip.w += before + after;
        }
        if seen(&text.clip) {
            tile.texts.push(text);
        }
    }
    tile
}

fn is_blank(cell: &Cell) -> bool {
    matches!(cell.value, CellValue::Empty)
}

fn is_words(cell: &Cell) -> bool {
    matches!(
        cell.value,
        CellValue::SharedString(_) | CellValue::InlineString(_)
    )
}

/// Whether a style lets a long line run into empty neighbours.
fn may_run(style: &Style) -> bool {
    !style.wrap
        && !style.clip
        && !style.shrink_to_fit
        && style.rotation == 0
        && !matches!(
            style.align,
            Some(HAlign::Fill | HAlign::Justify | HAlign::Distributed | HAlign::CenterContinuous)
        )
}

/// More than a cell's text can measure on one line, in twips.
fn longest(workbook: &Workbook, cell: &Cell, style: Option<&Style>) -> i64 {
    let half_points = style
        .and_then(|s| s.font_size_hp)
        .or(workbook.default_font_size_hp)
        .unwrap_or(22);
    let characters = display_text(workbook, cell).chars().count() as i64;
    characters * i64::from(half_points) * 11 + 60
}

/// The width of the empty cells a "center across selection" cell carries on
/// over: the ones after it that ask for the same.
fn continued(
    workbook: &Workbook,
    sheet: &Sheet,
    geometry: &GridGeometry,
    at: CellRef,
    empty: &dyn Fn(CellRef) -> bool,
) -> i64 {
    (at.col + 1..=at.col.saturating_add(REACH))
        .map(|col| CellRef::new(at.row, col))
        .take_while(|&next| {
            empty(next)
                && sheet
                    .cells
                    .get(next)
                    .and_then(|cell| workbook.styles.get(cell.style?))
                    .is_some_and(|style| style.align == Some(HAlign::CenterContinuous))
        })
        .map(|next| geometry.columns.size(next.col))
        .sum()
}

fn text_of(
    workbook: &Workbook,
    cell: &Cell,
    rect: Rect,
    effect: &conditional::CellEffect,
) -> Option<CellText> {
    let content = display_text(workbook, cell);
    if content.is_empty() {
        return None;
    }
    let plain = Style::default();
    let style = cell
        .style
        .and_then(|id| workbook.styles.get(id))
        .unwrap_or(&plain);
    let number = matches!(cell.value, CellValue::Number(_));
    let align = match style.align {
        Some(HAlign::Center | HAlign::CenterContinuous) => Align::Center,
        Some(HAlign::Right) => Align::Right,
        Some(_) => Align::Left,
        None => align_for(&cell.value),
    };
    Some(CellText {
        rect,
        clip: rect,
        number,
        general: match cell.value {
            CellValue::Number(value)
                if cell_number_format(workbook, cell)
                    .is_none_or(|format| format.eq_ignore_ascii_case("general")) =>
            {
                Some(value)
            }
            _ => None,
        },
        align,
        upright: match style.valign {
            Some(VAlign::Top | VAlign::Justify) => Upright::Top,
            Some(VAlign::Middle | VAlign::Distributed) => Upright::Middle,
            Some(VAlign::Bottom) | None => Upright::Bottom,
        },
        wrap: !number
            && (style.wrap || matches!(style.align, Some(HAlign::Justify | HAlign::Distributed))),
        shrink: style.shrink_to_fit,
        indent: i64::from(style.indent) * INDENT,
        rotation: style.rotation,
        underline: style.underline.is_some(),
        strike: style.strike,
        bold: effect.bold || style.bold,
        italic: style.italic,
        color: effect
            .font_color
            .clone()
            .or_else(|| display_color(workbook, cell).map(str::to_owned))
            .or_else(|| style.font_color.clone()),
        font_name: style
            .font_name
            .clone()
            .or_else(|| workbook.default_font_name.clone()),
        font_pt: style
            .font_size_hp
            .or(workbook.default_font_size_hp)
            .map(|half| half as f32 / 2.0),
        content,
    })
}
