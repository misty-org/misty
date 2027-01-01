use std::collections::BTreeMap;

use crate::docs::model::NodeId;

use crate::docs::layout::block::{BlockFragment, CellFragment};
use crate::docs::layout::page::{Page, PaginatedLayout};
use crate::docs::layout::units::{Point, Rect, Size, Twip};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TableOverflow {
    pub table: NodeId,
    pub top: Twip,
    pub height: Twip,
    pub scroll_width: Twip,
    pub viewport: Twip,
    pub offset: Twip,
}

impl TableOverflow {
    #[must_use]
    pub fn max_offset(&self) -> Twip {
        Twip((self.scroll_width.raw() - self.viewport.raw()).max(0))
    }
}

fn row_extent(cells: &[CellFragment]) -> i32 {
    cells
        .iter()
        .map(|cell| cell.x.raw() + cell.width.raw() + cell.cell_spacing.end.raw())
        .max()
        .unwrap_or(0)
}

fn table_row(fragment: &BlockFragment) -> Option<(NodeId, i32)> {
    match fragment {
        BlockFragment::TableRow { table, cells, .. } => Some((*table, row_extent(cells))),
        BlockFragment::Paragraph { .. } => None,
    }
}

fn extent_on(page: &Page, table: NodeId) -> Option<i32> {
    page.placed
        .iter()
        .filter_map(|placed| table_row(&placed.fragment))
        .filter(|(id, _)| *id == table)
        .map(|(_, extent)| extent)
        .max()
}

fn table_span(layout: &PaginatedLayout, hint: usize, table: NodeId) -> Option<(usize, usize, i32)> {
    let mut widest = extent_on(layout.pages.get(hint)?, table)?;
    let mut first = hint;
    while first > 0 {
        let Some(extent) = extent_on(&layout.pages[first - 1], table) else {
            break;
        };
        widest = widest.max(extent);
        first -= 1;
    }
    let mut last = hint;
    while last + 1 < layout.pages.len() {
        let Some(extent) = extent_on(&layout.pages[last + 1], table) else {
            break;
        };
        widest = widest.max(extent);
        last += 1;
    }
    Some((first, last, widest))
}

fn scroll_width(page: &Page, extent: i32) -> i32 {
    let left = page.content_area.origin.x.raw();
    let right_gutter =
        (page.page_size.width.raw() - left - page.content_area.size.width.raw()).max(0);
    left + extent + right_gutter
}

fn place_rows(page: &mut Page, table: NodeId, offset: i32) {
    let x = Twip(page.content_area.origin.x.raw() - offset);
    for placed in &mut page.placed {
        if matches!(&placed.fragment, BlockFragment::TableRow { table: id, .. } if *id == table) {
            placed.rect.origin.x = x;
        }
    }
}

#[must_use]
pub fn table_overflows(layout: &PaginatedLayout, index: usize) -> Vec<TableOverflow> {
    let Some(page) = layout.pages.get(index) else {
        return Vec::new();
    };
    let viewport = page.page_size.width.raw();
    let content_x = page.content_area.origin.x.raw();
    let mut bands: Vec<(NodeId, i32, i32, i32)> = Vec::new();
    for placed in &page.placed {
        let Some((table, extent)) = table_row(&placed.fragment) else {
            continue;
        };
        let top = placed.rect.origin.y.raw();
        let bottom = top + placed.fragment.height().raw();
        match bands.iter_mut().find(|band| band.0 == table) {
            Some(band) => {
                band.1 = band.1.min(top);
                band.2 = band.2.max(bottom);
                band.3 = band.3.max(extent);
            }
            None => bands.push((table, top, bottom, extent)),
        }
    }
    bands
        .into_iter()
        .filter(|&(_, _, _, extent)| content_x + extent > viewport)
        .map(|(table, top, bottom, _)| {
            let widest = table_span(layout, index, table).map_or(0, |(_, _, widest)| widest);
            let offset = page
                .placed
                .iter()
                .find(|placed| matches!(table_row(&placed.fragment), Some((id, _)) if id == table))
                .map_or(0, |placed| content_x - placed.rect.origin.x.raw());
            TableOverflow {
                table,
                top: Twip(top),
                height: Twip(bottom - top),
                scroll_width: Twip(scroll_width(page, widest)),
                viewport: Twip(viewport),
                offset: Twip(offset.max(0)),
            }
        })
        .collect()
}

pub fn scroll_table(
    layout: &mut PaginatedLayout,
    hint: usize,
    table: NodeId,
    offset: Twip,
) -> Option<Twip> {
    let (first, last, widest) = table_span(layout, hint, table)?;
    let page = &layout.pages[hint];
    let max = scroll_width(page, widest) - page.page_size.width.raw();
    if max <= 0 {
        return None;
    }
    let applied = offset.raw().clamp(0, max);
    for page in &mut layout.pages[first..=last] {
        place_rows(page, table, applied);
    }
    Some(Twip(applied))
}

pub fn apply_table_scroll(
    layout: &mut PaginatedLayout,
    offsets: &BTreeMap<NodeId, Twip>,
    reset: bool,
) {
    if offsets.is_empty() {
        return;
    }
    let mut range: BTreeMap<NodeId, i32> = BTreeMap::new();
    for page in &layout.pages {
        for placed in &page.placed {
            let Some((table, extent)) = table_row(&placed.fragment) else {
                continue;
            };
            if !offsets.contains_key(&table) {
                continue;
            }
            let max = scroll_width(page, extent) - page.page_size.width.raw();
            let entry = range.entry(table).or_insert(i32::MIN);
            *entry = (*entry).max(max);
        }
    }
    for page in &mut layout.pages {
        let tables: Vec<NodeId> = page
            .placed
            .iter()
            .filter_map(|placed| table_row(&placed.fragment).map(|(id, _)| id))
            .filter(|id| range.contains_key(id))
            .collect();
        for table in tables {
            let max = range.get(&table).map_or(0, |max| (*max).max(0));
            let wanted = if reset {
                0
            } else {
                offsets.get(&table).map_or(0, |offset| offset.raw())
            };
            place_rows(page, table, wanted.clamp(0, max));
        }
    }
}

#[must_use]
pub fn table_strip_page(layout: &PaginatedLayout, index: usize, table: NodeId) -> Option<Page> {
    let overflow = table_overflows(layout, index)
        .into_iter()
        .find(|overflow| overflow.table == table)?;
    let page = &layout.pages[index];
    let content_x = page.content_area.origin.x;
    let mut strip = page.clone();
    strip.clear_post_pagination();
    strip.separators.clear();
    strip.placed.retain(|placed| {
        matches!(&placed.fragment, BlockFragment::TableRow { table: id, .. } if *id == table)
    });
    for placed in &mut strip.placed {
        placed.rect.origin = Point::new(content_x, placed.rect.origin.y - overflow.top);
    }
    strip.page_size = Size::new(overflow.scroll_width, overflow.height);
    strip.content_area = Rect::new(
        Point::new(content_x, Twip::ZERO),
        Size::new(
            Twip((overflow.scroll_width.raw() - 2 * content_x.raw()).max(0)),
            overflow.height,
        ),
    );
    Some(strip)
}
