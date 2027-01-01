use crate::docs::model::NodeId;

use crate::docs::layout::block::BlockFragment;
use crate::docs::layout::block::TurnedContent;
use crate::docs::layout::model::{ModelPos, ModelRange};
use crate::docs::layout::page::{AnchorContent, PaginatedLayout};
use crate::docs::layout::text::GlyphRun;
use crate::docs::layout::text::Line;
use crate::docs::layout::text::LineBreak;
use crate::docs::layout::units::{Point, Rect, Size, Twip};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HitZone {
    Content,
    Outside,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HitResult {
    pub pos: ModelPos,
    pub zone: HitZone,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunningBand {
    Header,
    Footer,
}

#[derive(Clone, Copy, Debug)]
pub struct RunningHitResult {
    pub pos: ModelPos,
    pub band: RunningBand,
}

#[derive(Clone, Copy, Debug)]
struct CaretStop {
    x: Twip,
    offset: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct CellBox {
    left: Twip,
    right: Twip,
    top: Twip,
    bottom: Twip,
    turned: Option<TurnedContent>,
}

impl CellBox {
    fn contains_x(&self, x: i32) -> bool {
        x >= self.left.raw() && x < self.right.raw()
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        self.contains_x(x) && y >= self.top.raw() && y < self.bottom.raw()
    }

    fn area(&self) -> i64 {
        i64::from((self.right - self.left).raw()) * i64::from((self.bottom - self.top).raw())
    }
}

struct LineBox<'a> {
    page: u32,
    left: Twip,
    top: Twip,
    content_top: Twip,
    cell: Option<CellBox>,
    line: &'a Line,
}

impl<'a> LineBox<'a> {
    fn to_page(&self, rect: Rect) -> Rect {
        match self.cell.and_then(|cell| cell.turned) {
            Some(turned) => turned.orientation.rect_to_page(turned.frame, rect),
            None => rect,
        }
    }

    fn bottom(&self) -> i32 {
        self.top.raw() + self.line.height.raw()
    }

    fn run_text_box(&self, offset: u32) -> (Twip, Twip) {
        match shaped_run_at(self.line, offset) {
            Some(run) => {
                let baseline = self.content_top + run.origin.y;
                (baseline - run.ascent, run.ascent + run.descent)
            }
            None => (self.top, self.line.ascent + self.line.descent),
        }
    }

    fn contains_y(&self, y: i32) -> bool {
        y >= self.top.raw() && y < self.bottom()
    }

    fn cell_contains_x(&self, x: i32) -> bool {
        self.cell.is_none_or(|cell| cell.contains_x(x))
    }

    fn cell_x_distance(&self, x: i32) -> i32 {
        match self.cell {
            None => i32::MAX,
            Some(cell) if x < cell.left.raw() => cell.left.raw() - x,
            Some(cell) if x >= cell.right.raw() => x - cell.right.raw() + 1,
            Some(_) => 0,
        }
    }

    fn has_paintable_content(&self) -> bool {
        self.line.runs.iter().any(|run| !run.glyphs.is_empty())
            || !self.line.images.is_empty()
            || !self.line.fields.is_empty()
            || !self.line.notes.is_empty()
            || !self.line.text_boxes.is_empty()
            || !self.line.rules.is_empty()
            || !self.line.bars.is_empty()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TableBoundary {
    pub index: u32,
    pub x: Twip,
    pub y: Twip,
    pub length: Twip,
    pub extent: Twip,
    pub outer: bool,
    pub anchor: NodeId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TableChrome {
    pub table: NodeId,
    pub rect: Rect,
    pub columns: u32,
    pub rows: u32,
    pub column_edges: Vec<TableBoundary>,
    pub row_edges: Vec<TableBoundary>,
    pub clear_above: Twip,
    pub clear_before: Twip,
}

#[derive(Clone, Copy, Debug)]
pub struct LayoutSnapshot<'a> {
    layout: &'a PaginatedLayout,
}

impl<'a> LayoutSnapshot<'a> {
    #[must_use]
    pub fn new(layout: &'a PaginatedLayout) -> Self {
        Self { layout }
    }

    #[must_use]
    pub fn layout(&self) -> &'a PaginatedLayout {
        self.layout
    }

    #[must_use]
    pub fn hit_test(&self, page_number: u32, point: Point) -> Option<HitResult> {
        let lines = self.line_boxes_on(page_number);
        let mut page_lines: Vec<&LineBox<'_>> = lines.iter().collect();
        if page_lines.is_empty() {
            return None;
        }

        let (x, y) = (point.x.raw(), point.y.raw());

        let innermost = page_lines
            .iter()
            .filter_map(|lb| lb.cell.filter(|cell| cell.contains(x, y)))
            .min_by_key(CellBox::area);
        let confined = innermost.is_some();
        if let Some(cell) = innermost {
            page_lines.retain(|lb| lb.cell == Some(cell));
        } else if page_lines
            .iter()
            .any(|lb| lb.cell.is_none_or(|cell| cell.turned.is_none()))
        {
            page_lines.retain(|lb| lb.cell.is_none_or(|cell| cell.turned.is_none()));
        }
        let first = *page_lines.first()?;
        let point = match innermost.and_then(|cell| cell.turned) {
            Some(turned) => turned.orientation.to_content(turned.frame, point),
            None => point,
        };
        let (x, y) = (point.x.raw(), point.y.raw());

        let band: Vec<&LineBox<'_>> = page_lines
            .iter()
            .copied()
            .filter(|lb| lb.contains_y(y))
            .collect();
        let (lb, vertically_inside) = if !band.is_empty() {
            let chosen = band
                .iter()
                .copied()
                .find(|lb| lb.cell_contains_x(x))
                .or_else(|| band.iter().copied().min_by_key(|lb| lb.cell_x_distance(x)))
                .unwrap_or(band[0]);
            (chosen, true)
        } else {
            let nearest = page_lines
                .iter()
                .copied()
                .filter(|lb| confined || lb.has_paintable_content())
                .min_by(|a, b| {
                    vertical_distance(a, y)
                        .cmp(&vertical_distance(b, y))
                        .then_with(|| b.cell_contains_x(x).cmp(&a.cell_contains_x(x)))
                })
                .or_else(|| {
                    page_lines.iter().copied().min_by(|a, b| {
                        vertical_distance(a, y)
                            .cmp(&vertical_distance(b, y))
                            .then_with(|| b.cell_contains_x(x).cmp(&a.cell_contains_x(x)))
                    })
                })
                .unwrap_or(first);
            (nearest, false)
        };

        let stops = stops_for(lb.line, lb.left);
        let nearest = stop_on_line(lb.line, &stops, point.x);
        let horizontally_inside =
            point.x.raw() >= line_left(&stops).raw() && point.x.raw() <= line_right(&stops).raw();
        let zone = if vertically_inside && horizontally_inside {
            HitZone::Content
        } else {
            HitZone::Outside
        };
        Some(HitResult {
            pos: ModelPos::new(lb.line.range.start.node, nearest.offset),
            zone,
        })
    }

    #[must_use]
    pub fn line_edge(&self, pos: ModelPos, toward_end: bool) -> Option<ModelPos> {
        let lines = self.line_boxes_with_running(None);
        let lb = &lines[caret_start_line(&lines, pos)?];
        let stops = stops_for(lb.line, lb.left);
        let x = if toward_end { Twip(i32::MAX) } else { Twip(0) };
        let edge = stop_on_line(lb.line, &stops, x);
        Some(ModelPos::new(lb.line.range.start.node, edge.offset))
    }

    #[must_use]
    pub fn caret_rect(&self, pos: ModelPos) -> Option<(u32, Rect)> {
        self.caret_rect_on(pos, None)
    }

    #[must_use]
    pub fn caret_rect_on(&self, pos: ModelPos, on_page: Option<u32>) -> Option<(u32, Rect)> {
        let lines = self.line_boxes_with_running(on_page);
        let idx = caret_start_line(&lines, pos)?;
        let lb = &lines[idx];
        let stops = stops_for(lb.line, lb.left);
        let x = stops
            .iter()
            .rfind(|s| s.offset == pos.offset)
            .map_or_else(|| nearest_stop(&stops, lb.left).x, |s| s.x);
        let (top, height) = lb.run_text_box(pos.offset);
        let rect = Rect::new(Point::new(x, top), Size::new(Twip::ZERO, height));
        Some((lb.page, lb.to_page(rect)))
    }

    #[must_use]
    pub fn marker_rects(&self) -> Vec<(u32, Rect, NodeId)> {
        let mut out = Vec::new();
        for lb in self.line_boxes() {
            let mut min_x = i32::MAX;
            let mut max_x = i32::MIN;
            for run in lb.line.runs.iter().filter(|r| r.is_marker) {
                let start = lb.left.raw() + run.origin.x.raw();
                let width: i32 = run.glyphs.iter().map(|g| g.advance.raw()).sum();
                min_x = min_x.min(start);
                max_x = max_x.max(start + width);
            }
            if max_x <= min_x {
                continue;
            }
            let rect = Rect::new(
                Point::new(Twip(min_x), lb.top),
                Size::new(Twip(max_x - min_x), lb.line.height),
            );
            out.push((lb.page, lb.to_page(rect), lb.line.range.start.node));
        }
        out
    }

    #[must_use]
    pub fn cell_rect(&self, node: NodeId) -> Option<(u32, Rect)> {
        for page in &self.layout.pages {
            for placed in &page.placed {
                note_fragment_visit();
                if let Some(rect) = find_cell_rect(
                    &placed.fragment,
                    placed.rect.origin.x,
                    placed.rect.origin.y,
                    node,
                ) {
                    return Some((page.number, rect));
                }
            }
        }
        None
    }

    #[must_use]
    pub fn table_chrome_on_page(&self, page_number: u32) -> Vec<TableChrome> {
        let Some(page) = self.layout.pages.iter().find(|p| p.number == page_number) else {
            return Vec::new();
        };
        let mut rows: Vec<ChromeRow> = Vec::new();
        for placed in &page.placed {
            collect_chrome_rows(
                &placed.fragment,
                placed.rect.origin.x,
                placed.rect.origin.y,
                &mut rows,
            );
        }
        let mut chrome = chrome_from_rows(rows);
        if chrome.is_empty() {
            return chrome;
        }
        let lines = self.lines_painted_on(page_number);
        for table in &mut chrome {
            let (above, before) = clearance(&lines, table.rect);
            table.clear_above = above;
            table.clear_before = before;
        }
        chrome
    }

    fn lines_painted_on(&self, page_number: u32) -> Vec<LineBox<'a>> {
        let mut out = self.line_boxes_on(page_number);
        out.extend(self.text_box_line_boxes(page_number));
        for page in self.layout.pages.iter().filter(|p| p.number == page_number) {
            let running = page
                .header
                .iter()
                .chain(page.footer.iter())
                .chain(page.footnotes.iter());
            for placed in running {
                collect_fragment(
                    &placed.fragment,
                    placed.rect.origin.x,
                    placed.rect.origin.y,
                    page.number,
                    None,
                    &mut out,
                );
            }
        }
        out
    }

    #[must_use]
    pub fn selection_rects(&self, range: ModelRange) -> Vec<(u32, Rect)> {
        self.selection_rects_on(range, None)
    }

    #[must_use]
    pub fn selection_rects_on(&self, range: ModelRange, on_page: Option<u32>) -> Vec<(u32, Rect)> {
        self.covered_line_spans(range, on_page, |lb, lo, hi| {
            Rect::new(Point::new(lo, lb.top), Size::new(hi - lo, lb.line.height))
        })
    }

    fn covered_line_spans<F>(
        &self,
        range: ModelRange,
        on_page: Option<u32>,
        rect: F,
    ) -> Vec<(u32, Rect)>
    where
        F: Fn(&LineBox<'_>, Twip, Twip) -> Rect,
    {
        covered_line_spans_in(&self.line_boxes_with_running(on_page), range, rect)
    }

    #[must_use]
    pub fn decoration_rects(&self, range: ModelRange) -> Vec<(u32, Rect)> {
        self.decoration_rects_on(range, None)
    }

    #[must_use]
    pub fn decoration_rects_on(&self, range: ModelRange, on_page: Option<u32>) -> Vec<(u32, Rect)> {
        self.covered_line_spans(range, on_page, |lb, lo, hi| {
            decoration_box(lb, range, lo, hi)
        })
    }

    #[must_use]
    pub fn move_vertical(
        &self,
        pos: ModelPos,
        dir: Direction,
        goal_x: Option<Twip>,
    ) -> Option<ModelPos> {
        let lines = self.line_boxes();
        let cur = caret_start_line(&lines, pos)?;

        let affinity = goal_x.unwrap_or_else(|| {
            let cur_stops = stops_for(lines[cur].line, lines[cur].left);
            cur_stops
                .iter()
                .find(|s| s.offset == pos.offset)
                .map_or_else(|| nearest_stop(&cur_stops, lines[cur].left).x, |s| s.x)
        });

        let here = (lines[cur].page, lines[cur].top.raw());
        let zero_tall = lines[cur].line.height.raw() <= 0;
        let beyond = |index: usize| {
            let lb = &lines[index];
            let there = (lb.page, lb.top.raw());
            let level = zero_tall && there == here;
            match dir {
                Direction::Down => there > here || (level && index > cur),
                Direction::Up => there < here || (level && index < cur),
            }
        };
        let covered_rows: std::collections::HashSet<(u32, i32)> = lines
            .iter()
            .filter_map(|lb| {
                let cell = lb.cell?;
                cell.contains_x(affinity.raw())
                    .then_some((lb.page, cell.top.raw()))
            })
            .collect();
        let in_column = |lb: &LineBox<'_>| {
            lb.cell.is_none_or(|cell| {
                cell.contains_x(affinity.raw())
                    || !covered_rows.contains(&(lb.page, cell.top.raw()))
            })
        };
        let rank = |lb: &LineBox<'_>| {
            let rows = i64::from(lb.page) * 1_000_000 + i64::from(lb.top.raw());
            let hereness = i64::from(here.0) * 1_000_000 + i64::from(here.1);
            let vertical = match dir {
                Direction::Down => rows - hereness,
                Direction::Up => hereness - rows,
            };
            let zero_tall = i32::from(lb.line.height.raw() <= 0);
            (vertical, zero_tall, (lb.left.raw() - affinity.raw()).abs())
        };
        let ranked = |column_only: bool| {
            let mut candidates: Vec<usize> = lines
                .iter()
                .enumerate()
                .filter(|(index, lb)| beyond(*index) && (!column_only || in_column(lb)))
                .map(|(index, _)| index)
                .collect();
            candidates.sort_by_key(|&index| rank(&lines[index]));
            candidates
        };

        for target in ranked(true).into_iter().chain(ranked(false)) {
            let tgt = &lines[target];
            let stops = stops_for(tgt.line, tgt.left);
            let mut offset = nearest_stop(&stops, affinity).offset;
            if tgt.line.line_break == LineBreak::Wrap
                && offset == tgt.line.range.end.offset
                && let Some(inside) = visual_line_end(tgt.line)
            {
                offset = inside;
            }
            let landed = ModelPos::new(tgt.line.range.start.node, offset);
            if landed == pos {
                continue;
            }
            let Some(resolved) = caret_start_line(&lines, landed) else {
                continue;
            };
            if !beyond(resolved) {
                continue;
            }
            return Some(landed);
        }
        None
    }

    #[must_use]
    pub fn hit_test_running(&self, page_number: u32, point: Point) -> Option<RunningHitResult> {
        for band in [RunningBand::Header, RunningBand::Footer] {
            let lines = self.running_line_boxes(page_number, band);
            if lines.is_empty() {
                continue;
            }
            let (top, bottom) = lines.iter().fold((i32::MAX, i32::MIN), |(t, b), lb| {
                (t.min(lb.top.raw()), b.max(lb.bottom()))
            });
            let y = point.y.raw();
            if y < top || y > bottom {
                continue;
            }
            let x = point.x.raw();
            let chosen = lines
                .iter()
                .find(|lb| lb.contains_y(y))
                .or_else(|| lines.iter().min_by_key(|lb| (lb.top.raw() - y).abs()))?;
            let stops = stops_for(chosen.line, chosen.left);
            let nearest = nearest_stop(&stops, Twip(x));
            return Some(RunningHitResult {
                pos: ModelPos::new(chosen.line.range.start.node, nearest.offset),
                band,
            });
        }
        None
    }

    #[must_use]
    pub fn band_at(&self, page_number: u32, point: Point) -> Option<RunningBand> {
        let page = self
            .layout
            .pages
            .iter()
            .find(|page| page.number == page_number)?;
        let y = point.y.raw();
        if y < page.content_area.origin.y.raw() {
            return Some(RunningBand::Header);
        }
        if y > page.content_area.bottom().raw() {
            return Some(RunningBand::Footer);
        }
        None
    }

    #[must_use]
    pub fn nearest_in_band(
        &self,
        page_number: u32,
        point: Point,
        band: RunningBand,
    ) -> Option<ModelPos> {
        let lines = self.running_line_boxes(page_number, band);
        let y = point.y.raw();
        let chosen = lines
            .iter()
            .find(|lb| lb.contains_y(y))
            .or_else(|| lines.iter().min_by_key(|lb| (lb.top.raw() - y).abs()))?;
        let stops = stops_for(chosen.line, chosen.left);
        let nearest = nearest_stop(&stops, point.x);
        Some(ModelPos::new(chosen.line.range.start.node, nearest.offset))
    }

    fn line_boxes_with_running(&self, on_page: Option<u32>) -> Vec<LineBox<'a>> {
        let mut out = self.line_boxes();
        for page in &self.layout.pages {
            out.extend(self.text_box_line_boxes(page.number));
        }
        for page in &self.layout.pages {
            let running = on_page.is_none_or(|number| page.number == number);
            let repeated = page.header.iter().chain(page.footer.iter());
            let unique = page.footnotes.iter();
            for placed in repeated.filter(|_| running).chain(unique) {
                collect_fragment(
                    &placed.fragment,
                    placed.rect.origin.x,
                    placed.rect.origin.y,
                    page.number,
                    None,
                    &mut out,
                );
            }
        }
        out
    }

    fn text_box_line_boxes(&self, page_number: u32) -> Vec<LineBox<'a>> {
        self.text_box_line_boxes_where(page_number, true)
    }

    fn text_box_line_boxes_where(&self, page_number: u32, turned: bool) -> Vec<LineBox<'a>> {
        let mut out = Vec::new();
        for page in self.layout.pages.iter().filter(|p| p.number == page_number) {
            for anchor in &page.anchored {
                let (blocks, left, mut top) = match &anchor.content {
                    AnchorContent::TextBox {
                        blocks,
                        content_layout,
                        orientation,
                        ..
                    } => {
                        if !turned && !orientation.is_upright() {
                            continue;
                        }
                        let content = orientation.content_box(anchor.rect);
                        (
                            blocks,
                            content.origin.x + content_layout.origin.x,
                            content.origin.y + content_layout.origin.y,
                        )
                    }
                    AnchorContent::Table { rows } => {
                        (rows, anchor.rect.origin.x, anchor.rect.origin.y)
                    }
                    _ => continue,
                };
                for block in blocks {
                    collect_fragment(block, left, top, page.number, None, &mut out);
                    top = top + block.height();
                }
            }
        }
        let mut host = Vec::new();
        for page in self.layout.pages.iter().filter(|p| p.number == page_number) {
            for placed in &page.placed {
                collect_fragment(
                    &placed.fragment,
                    placed.rect.origin.x,
                    placed.rect.origin.y,
                    page.number,
                    None,
                    &mut host,
                );
            }
        }
        for line in &host {
            for text_box in &line.line.text_boxes {
                let left = line.left + text_box.origin.x + text_box.content_layout.origin.x;
                let mut top = line.top + text_box.origin.y + text_box.content_layout.origin.y;
                for block in &text_box.blocks {
                    collect_fragment(block, left, top, page_number, None, &mut out);
                    top = top + block.height();
                }
            }
        }
        out
    }

    #[must_use]
    pub fn hit_test_text_box(&self, page_number: u32, point: Point) -> Option<HitResult> {
        for page in self.layout.pages.iter().filter(|p| p.number == page_number) {
            for anchor in page.anchored.iter().rev() {
                let AnchorContent::TextBox {
                    blocks,
                    content_layout,
                    orientation,
                    ..
                } = &anchor.content
                else {
                    continue;
                };
                if orientation.is_upright() {
                    continue;
                }
                let local = orientation.to_content(anchor.rect, point);
                let content = orientation.content_box(anchor.rect);
                if !content.contains(local) {
                    continue;
                }
                let mut lines = Vec::new();
                let left = content.origin.x + content_layout.origin.x;
                let mut top = content.origin.y + content_layout.origin.y;
                for block in blocks {
                    collect_fragment(block, left, top, page.number, None, &mut lines);
                    top = top + block.height();
                }
                if let Some(hit) = resolve_text_box_hit(&lines, local) {
                    return Some(hit);
                }
            }
        }
        let lines = self.text_box_line_boxes_where(page_number, false);
        resolve_text_box_hit(&lines, point)
    }
}

fn resolve_text_box_hit(lines: &[LineBox<'_>], point: Point) -> Option<HitResult> {
    if lines.is_empty() {
        return None;
    }
    let (x, y) = (point.x.raw(), point.y.raw());
    let chosen = lines
        .iter()
        .find(|lb| lb.contains_y(y))
        .or_else(|| lines.iter().min_by_key(|lb| (lb.top.raw() - y).abs()))?;
    let stops = stops_for(chosen.line, chosen.left);
    let nearest = nearest_stop(&stops, Twip(x));
    Some(HitResult {
        pos: ModelPos::new(chosen.line.range.start.node, nearest.offset),
        zone: if chosen.contains_y(y) {
            HitZone::Content
        } else {
            HitZone::Outside
        },
    })
}

impl<'a> LayoutSnapshot<'a> {
    fn running_line_boxes(&self, page_number: u32, band: RunningBand) -> Vec<LineBox<'a>> {
        let mut out = Vec::new();
        for page in self.layout.pages.iter().filter(|p| p.number == page_number) {
            let fragments = match band {
                RunningBand::Header => &page.header,
                RunningBand::Footer => &page.footer,
            };
            for placed in fragments {
                collect_fragment(
                    &placed.fragment,
                    placed.rect.origin.x,
                    placed.rect.origin.y,
                    page.number,
                    None,
                    &mut out,
                );
            }
        }
        out
    }

    fn line_boxes_on(&self, page_number: u32) -> Vec<LineBox<'a>> {
        let mut out = Vec::new();
        for page in self.layout.pages.iter().filter(|p| p.number == page_number) {
            for placed in &page.placed {
                collect_fragment(
                    &placed.fragment,
                    placed.rect.origin.x,
                    placed.rect.origin.y,
                    page.number,
                    None,
                    &mut out,
                );
            }
        }
        out
    }

    fn line_boxes(&self) -> Vec<LineBox<'a>> {
        let mut out = Vec::new();
        for page in &self.layout.pages {
            for placed in &page.placed {
                collect_fragment(
                    &placed.fragment,
                    placed.rect.origin.x,
                    placed.rect.origin.y,
                    page.number,
                    None,
                    &mut out,
                );
            }
        }
        out
    }
}

pub struct PageWindowGeometry<'a> {
    lines: Vec<LineBox<'a>>,
}

impl core::fmt::Debug for PageWindowGeometry<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PageWindowGeometry")
            .field("lines", &self.lines.len())
            .finish()
    }
}

impl PageWindowGeometry<'_> {
    #[must_use]
    pub fn decoration_rects(&self, range: ModelRange) -> Vec<(u32, Rect)> {
        covered_line_spans_in(&self.lines, range, |lb, lo, hi| {
            decoration_box(lb, range, lo, hi)
        })
    }

    #[must_use]
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }
}

impl<'a> LayoutSnapshot<'a> {
    fn pages_numbered(&self, first: u32, last: u32) -> &'a [crate::docs::layout::page::Page] {
        let pages = self.layout.pages.as_slice();
        let start = pages.partition_point(|page| page.number < first);
        let end = pages.partition_point(|page| page.number <= last);
        pages.get(start..end.max(start)).unwrap_or_default()
    }

    #[must_use]
    pub fn page_window(&self, first: u32, last: u32) -> PageWindowGeometry<'a> {
        let mut lines = Vec::new();
        for page in self.pages_numbered(first, last) {
            for placed in &page.placed {
                collect_fragment(
                    &placed.fragment,
                    placed.rect.origin.x,
                    placed.rect.origin.y,
                    page.number,
                    None,
                    &mut lines,
                );
            }
        }
        let mut boxes = Vec::new();
        for host in &lines {
            for text_box in &host.line.text_boxes {
                let left = host.left + text_box.origin.x + text_box.content_layout.origin.x;
                let mut top = host.top + text_box.origin.y + text_box.content_layout.origin.y;
                for block in &text_box.blocks {
                    collect_fragment(block, left, top, host.page, None, &mut boxes);
                    top = top + block.height();
                }
            }
        }
        lines.extend(boxes);
        PageWindowGeometry { lines }
    }

    #[must_use]
    pub fn body_paragraphs_on_pages(&self, first: u32, last: u32) -> Vec<NodeId> {
        fn visit(
            fragment: &BlockFragment,
            seen: &mut std::collections::HashSet<NodeId>,
            out: &mut Vec<NodeId>,
        ) {
            match fragment {
                BlockFragment::Paragraph { id, .. } => {
                    if seen.insert(*id) {
                        out.push(*id);
                    }
                }
                BlockFragment::TableRow { cells, .. } => {
                    for cell in cells {
                        for block in &cell.blocks {
                            visit(block, seen, out);
                        }
                    }
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for page in self.pages_numbered(first, last) {
            for placed in &page.placed {
                visit(&placed.fragment, &mut seen, &mut out);
            }
        }
        out
    }
}

fn decoration_box(lb: &LineBox<'_>, range: ModelRange, lo: Twip, hi: Twip) -> Rect {
    let offset = range.start.offset.max(lb.line.range.start.offset);
    let (top, height) = lb.run_text_box(offset);
    Rect::new(Point::new(lo, top), Size::new(hi - lo, height))
}

fn covered_line_spans_in<F>(lines: &[LineBox<'_>], range: ModelRange, rect: F) -> Vec<(u32, Rect)>
where
    F: Fn(&LineBox<'_>, Twip, Twip) -> Rect,
{
    let Some(mut start_i) = caret_start_line(lines, range.start) else {
        return Vec::new();
    };
    let Some(mut end_i) = caret_end_line(lines, range.end) else {
        return Vec::new();
    };
    if start_i > end_i {
        std::mem::swap(&mut start_i, &mut end_i);
    }

    let mut rects = Vec::new();
    for (i, lb) in lines.iter().enumerate().take(end_i + 1).skip(start_i) {
        let stops = stops_for(lb.line, lb.left);
        let left = line_left(&stops);
        let right = line_right(&stops);
        let at = |off: u32| {
            stops
                .iter()
                .find(|s| s.offset == off)
                .map_or_else(|| nearest_stop(&stops, lb.left).x, |s| s.x)
        };
        let x0 = if i == start_i {
            at(range.start.offset)
        } else {
            left
        };
        let x1 = if i == end_i {
            at(range.end.offset)
        } else {
            right
        };
        let (lo, hi) = if x0.raw() <= x1.raw() {
            (x0, x1)
        } else {
            (x1, x0)
        };
        if lo.raw() == hi.raw() {
            continue;
        }
        rects.push((lb.page, lb.to_page(rect(lb, lo, hi))));
    }
    rects
}

#[cfg(test)]
thread_local! {
    static FRAGMENT_VISITS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

#[cfg(test)]
fn note_fragment_visit() {
    FRAGMENT_VISITS.with(|visits| visits.set(visits.get() + 1));
}

#[cfg(not(test))]
#[inline(always)]
fn note_fragment_visit() {}

#[cfg(test)]
fn reset_fragment_visits() {
    FRAGMENT_VISITS.with(|visits| visits.set(0));
}

#[cfg(test)]
fn fragment_visits() -> u64 {
    FRAGMENT_VISITS.with(core::cell::Cell::get)
}

struct ChromeRow {
    table: NodeId,
    left: Twip,
    top: Twip,
    height: Twip,
    cells: Vec<ChromeCell>,
}

struct ChromeCell {
    x: Twip,
    width: Twip,
    anchor: Option<NodeId>,
    column: usize,
    span: usize,
}

impl ChromeCell {
    const fn last_column(&self) -> usize {
        self.column + self.span - 1
    }
}

fn first_paragraph_in_blocks(blocks: &[BlockFragment]) -> Option<NodeId> {
    for block in blocks {
        match block {
            BlockFragment::Paragraph { id, .. } => return Some(*id),
            BlockFragment::TableRow { cells, .. } => {
                for cell in cells {
                    if let Some(id) = first_paragraph_in_blocks(&cell.blocks) {
                        return Some(id);
                    }
                }
            }
        }
    }
    None
}

fn collect_chrome_rows(fragment: &BlockFragment, left: Twip, top: Twip, out: &mut Vec<ChromeRow>) {
    note_fragment_visit();
    let BlockFragment::TableRow { table, cells, .. } = fragment else {
        return;
    };
    let row_height = fragment.height();
    let mut row = ChromeRow {
        table: *table,
        left,
        top,
        height: row_height,
        cells: Vec::with_capacity(cells.len()),
    };
    let mut column = 0usize;
    for cell in cells {
        let cell_x = left + cell.x;
        let span = cell.grid_span.max(1) as usize;
        row.cells.push(ChromeCell {
            x: cell_x,
            width: cell.width,
            anchor: first_paragraph_in_blocks(&cell.blocks),
            column,
            span,
        });
        column += span;
        if cell.rotation.is_some() {
            continue;
        }
        let content_left = cell_x + cell.margins.start;
        let cell_top = top + cell.cell_spacing.top;
        let mut content_top = cell_top + cell.content_y_offset(cell.box_height(row_height));
        for block in &cell.blocks {
            collect_chrome_rows(block, content_left, content_top, out);
            content_top = content_top + block.height();
        }
    }
    out.push(row);
}

fn chrome_from_rows(rows: Vec<ChromeRow>) -> Vec<TableChrome> {
    let mut order: Vec<NodeId> = Vec::new();
    let mut grouped: Vec<Vec<ChromeRow>> = Vec::new();
    for row in rows {
        match order.iter().position(|t| *t == row.table) {
            Some(i) => grouped[i].push(row),
            None => {
                order.push(row.table);
                grouped.push(vec![row]);
            }
        }
    }
    order
        .into_iter()
        .zip(grouped)
        .filter_map(|(table, rows)| chrome_for_table(table, &rows))
        .collect()
}

fn chrome_for_table(table: NodeId, rows: &[ChromeRow]) -> Option<TableChrome> {
    let first = rows.first()?;
    let columns = rows
        .iter()
        .filter_map(|r| r.cells.last().map(|c| c.last_column() + 1))
        .max()
        .unwrap_or(0);
    if columns == 0 {
        return None;
    }
    let top = first.top;
    let bottom = rows
        .last()
        .map_or(top, |last| last.top + last.height)
        .max(top);
    let left = rows
        .iter()
        .filter_map(|r| r.cells.first().map(|c| c.x))
        .min()
        .unwrap_or(first.left);
    let right = rows
        .iter()
        .filter_map(|r| r.cells.last().map(|c| c.x + c.width))
        .max()
        .unwrap_or(left);
    let height = Twip((bottom - top).raw().max(0));

    let last_row = rows.len().saturating_sub(1);
    let row_edges = rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| {
            let anchor = row.cells.iter().find_map(|c| c.anchor)?;
            Some(TableBoundary {
                index: u32::try_from(i).unwrap_or(u32::MAX),
                x: row.cells.first().map_or(row.left, |c| c.x),
                y: row.top + row.height,
                length: Twip(
                    (row.cells.last().map_or(right, |c| c.x + c.width)
                        - row.cells.first().map_or(left, |c| c.x))
                    .raw()
                    .max(0),
                ),
                extent: row.height,
                outer: i == last_row,
                anchor,
            })
        })
        .collect();

    let column_edges = (0..columns)
        .filter_map(|col| {
            let ending = |single: bool| {
                rows.iter().find_map(|row| {
                    row.cells
                        .iter()
                        .find(|cell| cell.last_column() == col && (!single || cell.span == 1))
                        .map(|cell| (cell, row))
                })
            };
            let (cell, _) = ending(true).or_else(|| ending(false))?;
            Some(TableBoundary {
                index: u32::try_from(col).unwrap_or(u32::MAX),
                x: cell.x + cell.width,
                y: top,
                length: height,
                extent: cell.width,
                outer: col + 1 == columns,
                anchor: cell.anchor.or_else(|| {
                    rows.iter().find_map(|row| {
                        row.cells
                            .iter()
                            .find(|c| c.column <= col && col <= c.last_column())
                            .and_then(|c| c.anchor)
                    })
                })?,
            })
        })
        .collect();

    Some(TableChrome {
        table,
        rect: Rect::new(
            Point::new(left, top),
            Size::new(Twip((right - left).raw().max(0)), height),
        ),
        columns: u32::try_from(columns).unwrap_or(u32::MAX),
        rows: u32::try_from(rows.len()).unwrap_or(u32::MAX),
        column_edges,
        row_edges,
        clear_above: top,
        clear_before: left,
    })
}

fn clearance(lines: &[LineBox<'_>], table: Rect) -> (Twip, Twip) {
    let (left, top) = (table.origin.x.raw(), table.origin.y.raw());
    let (right, bottom) = (left + table.size.width.raw(), top + table.size.height.raw());
    let mut above = top.max(0);
    let mut before = left.max(0);
    for lb in lines {
        let stops = stops_for(lb.line, lb.left);
        let lo = line_left(&stops).raw();
        let hi = line_right(&stops).raw().max(lo + 1);
        let (line_top, line_bottom) = (lb.top.raw(), lb.bottom());
        if line_bottom <= top && hi > left && lo < right {
            above = above.min(top - line_bottom);
        }
        if line_top < bottom && line_bottom > top && hi <= left {
            before = before.min(left - hi);
        }
    }
    (Twip(above), Twip(before))
}

fn blocks_hold_paragraph(block: &BlockFragment, node: NodeId) -> bool {
    match block {
        BlockFragment::Paragraph { id, .. } => *id == node,
        BlockFragment::TableRow { cells, .. } => cells
            .iter()
            .any(|cell| cell.blocks.iter().any(|b| blocks_hold_paragraph(b, node))),
    }
}

fn find_cell_rect(fragment: &BlockFragment, left: Twip, top: Twip, node: NodeId) -> Option<Rect> {
    note_fragment_visit();
    let BlockFragment::TableRow { cells, .. } = fragment else {
        return None;
    };
    let row_height = fragment.height();
    for cell in cells {
        let cell_x = left + cell.x;
        let content_left = cell_x + cell.margins.start;
        let cell_top = top + cell.cell_spacing.top;
        let mut content_top = cell_top + cell.content_y_offset(cell.box_height(row_height));
        if cell.rotation.is_some() {
            if cell
                .blocks
                .iter()
                .any(|block| blocks_hold_paragraph(block, node))
            {
                return Some(Rect::new(
                    Point::new(cell_x, cell_top),
                    Size::new(cell.width, cell.box_height(row_height)),
                ));
            }
            continue;
        }
        for block in &cell.blocks {
            if let Some(rect) = find_cell_rect(block, content_left, content_top, node) {
                return Some(rect);
            }
            content_top = content_top + block.height();
        }
        if cell
            .blocks
            .iter()
            .any(|b| matches!(b, BlockFragment::Paragraph { id, .. } if *id == node))
        {
            return Some(Rect::new(
                Point::new(cell_x, cell_top),
                Size::new(cell.width, cell.box_height(row_height)),
            ));
        }
    }
    None
}

fn collect_fragment<'a>(
    fragment: &'a BlockFragment,
    left: Twip,
    top: Twip,
    page: u32,
    cell: Option<CellBox>,
    out: &mut Vec<LineBox<'a>>,
) {
    match fragment {
        BlockFragment::Paragraph {
            lines, box_metrics, ..
        } => {
            let content_left = left + box_metrics.indent_start;
            let content_top = top + box_metrics.space_before;
            let mut y = content_top;
            for line in &lines.lines {
                out.push(LineBox {
                    page,
                    left: content_left,
                    top: y,
                    content_top,
                    cell,
                    line,
                });
                y = y + line.height;
            }
        }
        BlockFragment::TableRow { cells, .. } => {
            let row_height = fragment.height();
            let inherited_turn = cell.filter(|outer| outer.turned.is_some());
            for cell in cells {
                if let Some(outer) = inherited_turn {
                    let mut cell_top = top
                        + cell.cell_spacing.top
                        + cell.content_y_offset(cell.box_height(row_height));
                    let cell_left = left + cell.x + cell.margins.start;
                    for block in &cell.blocks {
                        collect_fragment(block, cell_left, cell_top, page, Some(outer), out);
                        cell_top = cell_top + block.height();
                    }
                    continue;
                }
                let cell_x0 = left + cell.x;
                let cell_y0 = top + cell.cell_spacing.top;
                let box_height = cell.box_height(row_height);
                let turned = cell.turned_content(Point::new(cell_x0, cell_y0));
                let cell_bounds = Some(CellBox {
                    left: cell_x0,
                    right: cell_x0 + cell.width,
                    top: cell_y0,
                    bottom: cell_y0 + box_height,
                    turned,
                });
                if let Some(turned) = turned {
                    let mut cell_top = turned.origin.y;
                    for block in &cell.blocks {
                        collect_fragment(block, turned.origin.x, cell_top, page, cell_bounds, out);
                        cell_top = cell_top + block.height();
                    }
                    continue;
                }
                let cell_left = cell_x0 + cell.margins.start;
                let mut cell_top = cell_y0 + cell.content_y_offset(box_height);
                for block in &cell.blocks {
                    collect_fragment(block, cell_left, cell_top, page, cell_bounds, out);
                    cell_top = cell_top + block.height();
                }
            }
        }
    }
}

fn stops_for(line: &Line, left: Twip) -> Vec<CaretStop> {
    let mut offsets = vec![line.range.start.offset, line.range.end.offset];
    for run in line.runs.iter().filter(|run| !run.is_marker) {
        for glyph in &run.glyphs {
            offsets.push(glyph.cluster);
        }
    }
    offsets.sort_unstable();
    offsets.dedup();
    let next_after = |c: u32| -> u32 {
        offsets
            .iter()
            .copied()
            .find(|&o| o > c)
            .unwrap_or(line.range.end.offset)
    };

    let mut stops = Vec::new();
    for (run_idx, run) in line.runs.iter().filter(|run| !run.is_marker).enumerate() {
        if run.is_leader {
            continue;
        }
        if line.fields.iter().any(|f| f.run as usize == run_idx) {
            continue;
        }
        let base = left + run.origin.x;
        if run.bidi_level % 2 == 0 {
            let mut x = base;
            for glyph in &run.glyphs {
                stops.push(CaretStop {
                    x,
                    offset: glyph.cluster,
                });
                x = x + glyph.advance;
            }
            if let Some(last) = run.glyphs.last() {
                stops.push(CaretStop {
                    x,
                    offset: next_after(last.cluster),
                });
            }
        } else {
            let mut x = base;
            for glyph in &run.glyphs {
                x = x + glyph.advance;
                stops.push(CaretStop {
                    x,
                    offset: glyph.cluster,
                });
            }
            if let Some(first) = run.glyphs.first() {
                stops.push(CaretStop {
                    x: base,
                    offset: next_after(first.cluster),
                });
            }
        }
    }

    if let Some(last_tab) = line.tab_extents.last()
        && line.runs.iter().all(|run| run.bidi_level % 2 == 0)
    {
        let tab_end = left + last_tab.end;
        let end = line.range.end.offset;
        if end > line.range.start.offset && stops.iter().all(|stop| stop.x < tab_end) {
            let before = end - 1;
            if !offsets.contains(&before) {
                for stop in stops.iter_mut().filter(|stop| stop.offset == end) {
                    stop.offset = before;
                }
            }
            if stops.is_empty() {
                stops.push(CaretStop {
                    x: empty_line_x(line, left),
                    offset: line.range.start.offset,
                });
            }
            stops.push(CaretStop {
                x: tab_end,
                offset: end,
            });
        }
    }

    if stops.is_empty() {
        stops.push(CaretStop {
            x: empty_line_x(line, left),
            offset: line.range.start.offset.min(line.range.end.offset),
        });
    }
    stops
}

fn empty_line_x(line: &Line, left: Twip) -> Twip {
    line.runs
        .iter()
        .find(|run| !run.is_marker && run.glyphs.is_empty())
        .map_or(left, |run| left + run.origin.x)
}

fn shaped_run_at(line: &Line, offset: u32) -> Option<&GlyphRun> {
    let mut best: Option<&GlyphRun> = None;
    for run in &line.runs {
        if run.ascent.is_zero() && run.descent.is_zero() {
            continue;
        }
        let Some(start) = run.glyphs.iter().map(|glyph| glyph.cluster).min() else {
            continue;
        };
        if start <= offset
            && best.is_none_or(|current| {
                current
                    .glyphs
                    .iter()
                    .map(|glyph| glyph.cluster)
                    .min()
                    .is_none_or(|current_start| current_start <= start)
            })
        {
            best = Some(run);
        }
    }
    best.or_else(|| {
        line.runs
            .iter()
            .find(|run| !(run.ascent.is_zero() && run.descent.is_zero()))
    })
}

fn visual_line_end(line: &Line) -> Option<u32> {
    let mut last = None;
    for run in line.runs.iter().filter(|run| !run.is_marker) {
        for glyph in &run.glyphs {
            if !glyph.is_whitespace {
                last = Some(glyph.cluster);
            }
        }
    }
    let last = last?;
    let mut offsets: Vec<u32> = line
        .runs
        .iter()
        .filter(|run| !run.is_marker)
        .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.cluster))
        .collect();
    offsets.sort_unstable();
    offsets.dedup();
    Some(
        offsets
            .into_iter()
            .find(|&offset| offset > last)
            .unwrap_or(line.range.end.offset),
    )
}

fn stop_on_line(line: &Line, stops: &[CaretStop], x: Twip) -> CaretStop {
    if stops.is_empty() {
        return CaretStop {
            x,
            offset: line.range.start.offset,
        };
    }
    let mut nearest = nearest_stop(stops, x);
    if line.line_break == LineBreak::Wrap
        && nearest.offset == line.range.end.offset
        && let Some(offset) = visual_line_end(line)
    {
        nearest = CaretStop {
            x: stops
                .iter()
                .find(|stop| stop.offset == offset)
                .map_or(nearest.x, |stop| stop.x),
            offset,
        };
    }
    nearest
}

fn nearest_stop(stops: &[CaretStop], x: Twip) -> CaretStop {
    stops
        .iter()
        .copied()
        .min_by_key(|s| (s.x.raw() - x.raw()).abs())
        .unwrap_or(CaretStop { x, offset: 0 })
}

fn line_left(stops: &[CaretStop]) -> Twip {
    stops.iter().map(|s| s.x).min().unwrap_or(Twip::ZERO)
}

fn line_right(stops: &[CaretStop]) -> Twip {
    stops.iter().map(|s| s.x).max().unwrap_or(Twip::ZERO)
}

fn vertical_distance(lb: &LineBox<'_>, y: i32) -> i32 {
    if y < lb.top.raw() {
        lb.top.raw() - y
    } else if y >= lb.bottom() {
        y - lb.bottom() + 1
    } else {
        0
    }
}

fn caret_start_line(lines: &[LineBox<'_>], pos: ModelPos) -> Option<usize> {
    let mut end_match = None;
    for (i, lb) in lines.iter().enumerate() {
        if lb.line.range.start.node != pos.node {
            continue;
        }
        let start = lb.line.range.start.offset;
        let end = lb.line.range.end.offset;
        if start <= pos.offset && pos.offset < end {
            return Some(i);
        }
        if pos.offset == end {
            end_match = Some(i);
        }
    }
    end_match
}

fn caret_end_line(lines: &[LineBox<'_>], pos: ModelPos) -> Option<usize> {
    let mut cover = None;
    for (i, lb) in lines.iter().enumerate() {
        if lb.line.range.start.node != pos.node {
            continue;
        }
        let start = lb.line.range.start.offset;
        let end = lb.line.range.end.offset;
        if pos.offset == end {
            return Some(i);
        }
        if cover.is_none() && start <= pos.offset && pos.offset < end {
            cover = Some(i);
        }
    }
    cover
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::layout::block::{BlockFragment, BoxMetrics, BreakControl};
    use crate::docs::layout::page::{PaginatedLayout, PlacedFragment};
    use crate::docs::layout::paginate::{PageConfig, paginate};
    use crate::docs::layout::text::{
        Decoration, FontId, Glyph, GlyphRun, Line, LineBreak, LineLayout,
    };
    use crate::docs::layout::units::Size;
    use crate::docs::model::NodeId;
    use crate::docs::model::v1::SectionId;

    const ADV: i32 = 100;
    const LINE_H: i32 = 240;
    const MARGIN: i32 = 1_440;

    fn node(id: u64) -> NodeId {
        NodeId::from_parts(id, 1).unwrap()
    }

    fn letter_config() -> PageConfig {
        PageConfig {
            section: SectionId::new(node(9)),
            page_size: Size::new(Twip(12_240), Twip(15_840)),
            margin_top: Twip(MARGIN),
            margin_bottom: Twip(MARGIN),
            margin_start: Twip(MARGIN),
            margin_end: Twip(MARGIN),
            header_distance: Twip(720),
            footer_distance: Twip(720),
            header_height: Twip::ZERO,
            footer_height: Twip::ZERO,
        }
    }

    fn ltr_para(id: u64, line_lens: &[u32]) -> BlockFragment {
        let n = node(id);
        let total: u32 = line_lens.iter().sum();
        let mut off = 0u32;
        let mut baseline = LINE_H;
        let mut lines = Vec::new();
        for (li, &len) in line_lens.iter().enumerate() {
            let start = off;
            let glyphs = (0..len)
                .map(|i| Glyph {
                    id: 1,
                    advance: Twip(ADV),
                    cluster: start + i,
                    is_whitespace: false,
                })
                .collect();
            let run = GlyphRun {
                is_marker: false,
                is_leader: false,
                node: None,
                font: FontId(0),
                size: Twip(LINE_H),
                ascent: Twip(0),
                descent: Twip(0),
                character_scale_percent: 100,
                color: [0, 0, 0, 255],
                origin: Point::new(Twip::ZERO, Twip(baseline)),
                bidi_level: 0,
                decoration: Decoration::default(),
                highlight: None,
                shading: None,
                glyphs,
            };
            off += len;
            lines.push(Line {
                runs: vec![run],
                ascent: Twip(LINE_H),
                descent: Twip::ZERO,
                height: Twip(LINE_H),
                clip: false,
                range: ModelRange::new(ModelPos::new(n, start), ModelPos::new(n, off)),
                line_break: if li + 1 == line_lens.len() {
                    LineBreak::ParagraphEnd
                } else {
                    LineBreak::Wrap
                },
                page_break_after: false,
                bars: Vec::new(),
                images: Vec::new(),
                fields: Vec::new(),
                notes: Vec::new(),
                text_boxes: Vec::new(),
                rules: Vec::new(),
                tab_extents: Vec::new(),
                charts: Vec::new(),
            });
            baseline += LINE_H;
        }
        let _ = total;
        BlockFragment::Paragraph {
            id: n,
            lines: LineLayout { lines },
            box_metrics: BoxMetrics::default(),
            break_control: BreakControl::default(),
            decor: crate::docs::layout::block::ParagraphDecor::default(),
        }
    }

    fn rtl_para(id: u64, n: u32) -> BlockFragment {
        let node = node(id);
        let glyphs = (0..n)
            .map(|visual| Glyph {
                id: 1,
                advance: Twip(ADV),
                cluster: n - 1 - visual,
                is_whitespace: false,
            })
            .collect();
        let run = GlyphRun {
            is_marker: false,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip(LINE_H),
            ascent: Twip(0),
            descent: Twip(0),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip::ZERO, Twip(LINE_H)),
            bidi_level: 1,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs,
        };
        let line = Line {
            runs: vec![run],
            ascent: Twip(LINE_H),
            descent: Twip::ZERO,
            height: Twip(LINE_H),
            clip: false,
            range: ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, n)),
            line_break: LineBreak::ParagraphEnd,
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
        BlockFragment::Paragraph {
            id: node,
            lines: LineLayout { lines: vec![line] },
            box_metrics: BoxMetrics::default(),
            break_control: BreakControl::default(),
            decor: crate::docs::layout::block::ParagraphDecor::default(),
        }
    }

    fn layout(fragments: &[BlockFragment]) -> PaginatedLayout {
        paginate(fragments, &letter_config())
    }

    fn with_indent(fragment: BlockFragment, indent: Twip) -> BlockFragment {
        match fragment {
            BlockFragment::Paragraph {
                id,
                lines,
                mut box_metrics,
                break_control,
                decor,
            } => {
                box_metrics.indent_start = indent;
                BlockFragment::Paragraph {
                    id,
                    lines,
                    box_metrics,
                    break_control,
                    decor,
                }
            }
            other => other,
        }
    }

    fn with_space_before(fragment: BlockFragment, space: Twip) -> BlockFragment {
        match fragment {
            BlockFragment::Paragraph {
                id,
                lines,
                mut box_metrics,
                break_control,
                decor,
            } => {
                box_metrics.space_before = space;
                BlockFragment::Paragraph {
                    id,
                    lines,
                    box_metrics,
                    break_control,
                    decor,
                }
            }
            other => other,
        }
    }

    #[test]
    fn indent_shifts_caret_and_hit_geometry_to_the_content_column() {
        let indent = Twip(720);
        let n = node(1);
        let pos0 = ModelPos::new(n, 0);

        let plain = layout(&[ltr_para(1, &[3])]);
        let plain_x = LayoutSnapshot::new(&plain)
            .caret_rect(pos0)
            .expect("plain caret")
            .1
            .origin
            .x;

        let indented = layout(&[with_indent(ltr_para(1, &[3]), indent)]);
        let snap = LayoutSnapshot::new(&indented);
        let (page, rect) = snap.caret_rect(pos0).expect("indented caret");
        assert_eq!(
            rect.origin.x,
            plain_x + indent,
            "caret starts at margin + indent, matching the painted glyphs"
        );

        let center = Point::new(rect.origin.x, Twip(rect.origin.y.raw() + LINE_H / 2));
        let hit = snap
            .hit_test(page, center)
            .expect("hit at the content column");
        assert_eq!(hit.pos, pos0);
        assert_eq!(hit.zone, HitZone::Content);
    }

    #[test]
    fn caret_and_hit_test_round_trip() {
        let frags = vec![ltr_para(1, &[3, 3, 3])];
        let paginated = layout(&frags);
        let snap = LayoutSnapshot::new(&paginated);
        let n = node(1);

        for off in [0u32, 1, 3, 4, 6, 9] {
            let pos = ModelPos::new(n, off);
            let (page, rect) = snap.caret_rect(pos).expect("a caret for every offset");
            assert_eq!(rect.size.width, Twip::ZERO, "caret is zero-width");
            assert_eq!(rect.size.height, Twip(LINE_H), "caret is line-height tall");
            let center = Point::new(rect.origin.x, Twip(rect.origin.y.raw() + LINE_H / 2));
            let hit = snap.hit_test(page, center).expect("a hit inside content");
            assert_eq!(hit.pos, pos, "caret→hit round-trips for offset {off}");
            assert_eq!(hit.zone, HitZone::Content);
        }
    }

    #[test]
    fn merged_cell_hit_geometry_uses_margins_and_the_full_vertical_alignment_box() {
        use crate::docs::layout::block::{
            CellBorders, CellContentMargins, CellFragment, CellVAlign, CellVerticalMerge,
        };
        let inner = ltr_para(100, &[1]);
        let row = BlockFragment::TableRow {
            id: node(10),
            table: node(20),
            cells: vec![CellFragment {
                rotation: None,
                id: node(11),
                grid_span: 1,
                x: Twip(200),
                width: Twip(3000),
                cell_spacing: Default::default(),
                blocks: vec![inner],
                margins: CellContentMargins {
                    top: Twip(50),
                    start: Twip(120),
                    bottom: Twip(50),
                    end: Twip::ZERO,
                },
                vertical_alignment: CellVAlign::Bottom,
                vertical_merge: CellVerticalMerge::Restart { height: Twip(1000) },
                borders: CellBorders::default(),
                border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
                table_borders: CellBorders::default(),
                shading: None,
            }],
            height: Twip(500),
            can_split: false,
            header: false,
            merge_keep_next: true,
            clip: false,
        };
        let mut lines = Vec::new();
        collect_fragment(&row, Twip(100), Twip(200), 1, None, &mut lines);

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].left, Twip(420));
        assert_eq!(lines[0].top, Twip(910));
    }

    fn blank_para(id: u64) -> BlockFragment {
        let n = node(id);
        BlockFragment::Paragraph {
            id: n,
            lines: LineLayout {
                lines: vec![blank_line(n)],
            },
            box_metrics: BoxMetrics::default(),
            break_control: BreakControl::default(),
            decor: crate::docs::layout::block::ParagraphDecor::default(),
        }
    }

    fn image_para(id: u64, height: i32) -> BlockFragment {
        let n = node(id);
        let mut line = blank_line(n);
        line.images = vec![crate::docs::layout::text::InlineImage {
            opacity: None,
            media: "word/media/image1.png".to_owned(),
            origin: Point::new(Twip::ZERO, Twip::ZERO),
            size: Size::new(Twip(1_000), Twip(height)),
            crop: None,
            transform: crate::docs::layout::text::InlineTransform::default(),
        }];
        line.ascent = Twip(height);
        line.height = Twip(height);
        BlockFragment::Paragraph {
            id: n,
            lines: LineLayout { lines: vec![line] },
            box_metrics: BoxMetrics::default(),
            break_control: BreakControl::default(),
            decor: crate::docs::layout::block::ParagraphDecor::default(),
        }
    }

    fn blank_line(n: NodeId) -> Line {
        Line {
            runs: Vec::new(),
            ascent: Twip(LINE_H),
            descent: Twip::ZERO,
            height: Twip(LINE_H),
            clip: false,
            range: ModelRange::new(ModelPos::new(n, 0), ModelPos::new(n, 0)),
            line_break: LineBreak::ParagraphEnd,
            page_break_after: false,
            bars: Vec::new(),
            images: Vec::new(),
            fields: Vec::new(),
            notes: Vec::new(),
            text_boxes: Vec::new(),
            rules: Vec::new(),
            tab_extents: Vec::new(),
            charts: Vec::new(),
        }
    }

    fn cell_of(
        id: u64,
        x: i32,
        width: i32,
        valign: crate::docs::layout::block::CellVAlign,
        blocks: Vec<BlockFragment>,
    ) -> crate::docs::layout::block::CellFragment {
        use crate::docs::layout::block::{
            CellBorders, CellContentMargins, CellFragment, CellVerticalMerge,
        };
        CellFragment {
            rotation: None,
            id: node(id),
            grid_span: 1,
            x: Twip(x),
            width: Twip(width),
            cell_spacing: Default::default(),
            blocks,
            margins: CellContentMargins::default(),
            vertical_alignment: valign,
            vertical_merge: CellVerticalMerge::None,
            borders: CellBorders::default(),
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading: None,
        }
    }

    fn row_of(
        id: u64,
        height: i32,
        cells: Vec<crate::docs::layout::block::CellFragment>,
    ) -> BlockFragment {
        BlockFragment::TableRow {
            id: node(id),
            table: node(id + 1),
            cells,
            height: Twip(height),
            can_split: false,
            header: false,
            merge_keep_next: false,
            clip: false,
        }
    }

    #[test]
    fn clicking_an_empty_cell_stays_in_that_cell() {
        use crate::docs::layout::block::CellVAlign;
        let row = row_of(
            10,
            1_200,
            vec![
                cell_of(
                    11,
                    0,
                    3_000,
                    CellVAlign::Bottom,
                    vec![ltr_para(100, &[10, 10, 10])],
                ),
                cell_of(12, 3_000, 3_000, CellVAlign::Bottom, vec![blank_para(200)]),
            ],
        );
        let snap_owner = layout(&[row]);
        let snap = LayoutSnapshot::new(&snap_owner);

        for dy in [10, 200, 600, 900, 1_100] {
            let point = Point::new(Twip(MARGIN + 4_500), Twip(MARGIN + dy));
            let hit = snap.hit_test(1, point).expect("a hit inside the row");
            assert_eq!(
                hit.pos.node,
                node(200),
                "click at +{dy} in the empty value cell must land in that cell"
            );
        }
        let hit = snap
            .hit_test(1, Point::new(Twip(MARGIN + 500), Twip(MARGIN + 200)))
            .expect("a hit in the label cell");
        assert_eq!(hit.pos.node, node(100));
    }

    #[test]
    fn clicking_an_image_only_cell_stays_in_that_cell() {
        use crate::docs::layout::block::CellVAlign;
        let row = row_of(
            10,
            2_400,
            vec![
                cell_of(11, 0, 3_000, CellVAlign::Top, vec![image_para(100, 600)]),
                cell_of(
                    12,
                    3_000,
                    3_000,
                    CellVAlign::Top,
                    vec![ltr_para(200, &[3, 3, 3, 3, 3, 3, 3, 3])],
                ),
            ],
        );
        let owner = layout(&[row]);
        let snap = LayoutSnapshot::new(&owner);

        for dy in [100, 800, 1_500, 2_300] {
            let point = Point::new(Twip(MARGIN + 500), Twip(MARGIN + dy));
            let hit = snap.hit_test(1, point).expect("a hit inside the row");
            assert_eq!(
                hit.pos.node,
                node(100),
                "click at +{dy} in the picture cell must land in that cell"
            );
        }
        let hit = snap
            .hit_test(1, Point::new(Twip(MARGIN + 4_000), Twip(MARGIN + 800)))
            .expect("a hit in the text cell");
        assert_eq!(hit.pos.node, node(200));
    }

    #[test]
    fn clicking_below_a_cells_text_stays_in_that_cell() {
        use crate::docs::layout::block::CellVAlign;
        let row = row_of(
            10,
            1_200,
            vec![cell_of(
                11,
                0,
                3_000,
                CellVAlign::Top,
                vec![ltr_para(100, &[4])],
            )],
        );
        let owner = layout(&[row, ltr_para(30, &[4])]);
        let snap = LayoutSnapshot::new(&owner);

        let hit = snap
            .hit_test(1, Point::new(Twip(MARGIN + 500), Twip(MARGIN + 1_100)))
            .expect("a hit inside the cell");
        assert_eq!(hit.pos.node, node(100), "still the cell the user clicked");
    }

    #[test]
    fn clicking_under_a_cells_last_empty_paragraph_lands_in_that_paragraph() {
        use crate::docs::layout::block::CellVAlign;
        let row = row_of(
            10,
            1_600,
            vec![cell_of(
                11,
                0,
                3_000,
                CellVAlign::Top,
                vec![ltr_para(100, &[4]), blank_para(200)],
            )],
        );
        let owner = layout(&[row]);
        let snap = LayoutSnapshot::new(&owner);

        let hit = snap
            .hit_test(1, Point::new(Twip(MARGIN + 500), Twip(MARGIN + 1_200)))
            .expect("a hit inside the cell");
        assert_eq!(
            hit.pos.node,
            node(200),
            "the cell's last (empty) paragraph, not the text above it"
        );
    }

    #[test]
    fn clicking_a_nested_cell_resolves_to_the_innermost_cell() {
        use crate::docs::layout::block::CellVAlign;
        let inner = row_of(
            40,
            800,
            vec![cell_of(
                41,
                200,
                1_000,
                CellVAlign::Top,
                vec![blank_para(300)],
            )],
        );
        let outer = row_of(
            10,
            1_600,
            vec![cell_of(
                11,
                0,
                3_000,
                CellVAlign::Top,
                vec![ltr_para(100, &[4]), inner],
            )],
        );
        let owner = layout(&[outer]);
        let snap = LayoutSnapshot::new(&owner);

        let hit = snap
            .hit_test(1, Point::new(Twip(MARGIN + 700), Twip(MARGIN + 900)))
            .expect("a hit inside the nested cell");
        assert_eq!(hit.pos.node, node(300), "the innermost cell wins");
        let hit = snap
            .hit_test(1, Point::new(Twip(MARGIN + 2_500), Twip(MARGIN + 900)))
            .expect("a hit in the outer cell");
        assert_eq!(hit.pos.node, node(100));
    }

    #[test]
    fn move_up_always_leaves_the_line_it_started_on() {
        let degenerate = {
            let n = node(50);
            let mut lines = Vec::new();
            for _ in 0..3 {
                lines.push(blank_line(n));
            }
            BlockFragment::Paragraph {
                id: n,
                lines: LineLayout { lines },
                box_metrics: BoxMetrics::default(),
                break_control: BreakControl::default(),
                decor: crate::docs::layout::block::ParagraphDecor::default(),
            }
        };
        let owner = layout(&[ltr_para(1, &[4]), degenerate]);
        let snap = LayoutSnapshot::new(&owner);

        let start = ModelPos::new(node(50), 0);
        let (_, from) = snap.caret_rect(start).expect("a caret in the paragraph");
        let up = snap
            .move_vertical(start, Direction::Up, None)
            .expect("Up from inside the document is not the top");
        let (_, to) = snap.caret_rect(up).expect("a caret at the destination");
        assert!(
            to.origin.y.raw() < from.origin.y.raw(),
            "Up must move the caret UP: {} -> {}",
            from.origin.y.raw(),
            to.origin.y.raw()
        );
    }

    #[test]
    fn a_short_line_clamps_the_caret_without_eating_the_goal_column() {
        let owner = layout(&[
            ltr_para(1, &[40]),
            ltr_para(2, &[3]),
            blank_para(3),
            ltr_para(4, &[40]),
        ]);
        let snap = LayoutSnapshot::new(&owner);
        let column_of = |pos| snap.caret_rect(pos).expect("a caret").1.origin.x.raw();

        let start = ModelPos::new(node(1), 30);
        let goal = Twip(column_of(start));
        assert_eq!(
            goal.raw(),
            MARGIN + 30 * ADV,
            "the column the walk starts at"
        );

        let short = snap
            .move_vertical(start, Direction::Down, Some(goal))
            .expect("Down onto the short line");
        assert_eq!(
            short,
            ModelPos::new(node(2), 3),
            "clamped to the short line"
        );
        assert_eq!(column_of(short), MARGIN + 3 * ADV, "…at its own end");

        let empty = snap
            .move_vertical(short, Direction::Down, Some(goal))
            .expect("Down onto the empty paragraph");
        assert_eq!(empty, ModelPos::new(node(3), 0));
        assert_eq!(column_of(empty), MARGIN, "…which offers only the margin");

        let restored = snap
            .move_vertical(empty, Direction::Down, Some(goal))
            .expect("Down onto the next long line");
        assert_eq!(
            column_of(restored),
            goal.raw(),
            "the long line below two short ones must be entered at the goal column, \
             not at {}",
            column_of(empty)
        );

        let mut walk = start;
        for _ in 0..3 {
            walk = snap
                .move_vertical(walk, Direction::Down, None)
                .expect("the same three presses, uncarried");
        }
        assert_eq!(
            column_of(walk),
            MARGIN,
            "without a goal column the walk is stuck at the empty paragraph's x"
        );
    }

    #[test]
    fn hit_test_routes_a_click_to_the_clicked_column() {
        use crate::docs::layout::block::{
            CellBorders, CellContentMargins, CellFragment, CellVAlign, CellVerticalMerge,
        };
        let cell = |id: u64, x: i32, width: i32, para: u64| CellFragment {
            rotation: None,
            id: node(id),
            grid_span: 1,
            x: Twip(x),
            width: Twip(width),
            cell_spacing: Default::default(),
            blocks: vec![ltr_para(para, &[1])],
            margins: CellContentMargins::default(),
            vertical_alignment: CellVAlign::Top,
            vertical_merge: CellVerticalMerge::None,
            borders: CellBorders::default(),
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading: None,
        };
        let row = BlockFragment::TableRow {
            id: node(10),
            table: node(20),
            cells: vec![cell(11, 0, 3000, 100), cell(12, 3000, 3000, 200)],
            height: Twip(500),
            can_split: false,
            header: false,
            merge_keep_next: false,
            clip: false,
        };
        let paginated = layout(&[row]);
        let snap = LayoutSnapshot::new(&paginated);

        let y = Twip(MARGIN + LINE_H / 2);
        let hit_a = snap
            .hit_test(1, Point::new(Twip(MARGIN + 500), y))
            .expect("hit in column A");
        assert_eq!(
            hit_a.pos.node,
            node(100),
            "click in column 1 → column 1 cell"
        );
        let hit_b = snap
            .hit_test(1, Point::new(Twip(MARGIN + 4000), y))
            .expect("hit in column B");
        assert_eq!(
            hit_b.pos.node,
            node(200),
            "click in column 2 → column 2 cell"
        );
    }

    #[test]
    fn whitespace_between_table_and_body_prefers_the_closer_line() {
        use crate::docs::layout::block::{
            CellBorders, CellContentMargins, CellFragment, CellVAlign, CellVerticalMerge,
        };
        let table_cell = CellFragment {
            rotation: None,
            id: node(11),
            grid_span: 1,
            x: Twip::ZERO,
            width: Twip(3000),
            cell_spacing: Default::default(),
            blocks: vec![ltr_para(12, &[1])],
            margins: CellContentMargins::default(),
            vertical_alignment: CellVAlign::Top,
            vertical_merge: CellVerticalMerge::None,
            borders: CellBorders::default(),
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading: None,
        };
        let table = BlockFragment::TableRow {
            id: node(10),
            table: node(20),
            cells: vec![table_cell],
            height: Twip(500),
            can_split: false,
            header: false,
            merge_keep_next: false,
            clip: false,
        };
        let paginated = layout(&[table, with_space_before(ltr_para(30, &[1]), Twip(1000))]);
        let snap = LayoutSnapshot::new(&paginated);
        let lines = snap.line_boxes();
        let table_line = lines
            .iter()
            .find(|lb| lb.line.range.start.node == node(12))
            .expect("table line");
        let body_line = lines
            .iter()
            .find(|lb| lb.line.range.start.node == node(30))
            .expect("body line");
        assert!(body_line.top.raw() > table_line.bottom());
        let cell_bottom = table_line
            .cell
            .expect("the table line knows its cell")
            .bottom;

        let y = Twip(MARGIN + 1_200);
        assert!(
            y.raw() >= cell_bottom.raw(),
            "the point is outside the cell"
        );
        assert!(y.raw() - table_line.bottom() > body_line.top.raw() - y.raw());
        let hit = snap
            .hit_test(1, Point::new(Twip(MARGIN + 500), y))
            .expect("whitespace still resolves");
        assert_eq!(hit.pos.node, node(30));
        assert_eq!(hit.zone, HitZone::Outside);
    }

    #[test]
    fn clicking_past_a_lines_end_snaps_to_the_line_end() {
        let frags = vec![ltr_para(1, &[3, 3, 3])];
        let paginated = layout(&frags);
        let snap = LayoutSnapshot::new(&paginated);
        let far_right = Point::new(Twip(MARGIN + 10_000), Twip(MARGIN + LINE_H / 2));
        let hit = snap.hit_test(1, far_right).expect("still resolves");
        assert_eq!(hit.pos, ModelPos::new(node(1), 3), "snaps to the line end");
        assert_eq!(
            hit.zone,
            HitZone::Outside,
            "past the ink is outside content"
        );
    }

    #[test]
    fn selection_over_multiple_lines_yields_one_box_per_line() {
        let frags = vec![ltr_para(1, &[3, 3, 3])];
        let paginated = layout(&frags);
        let snap = LayoutSnapshot::new(&paginated);
        let n = node(1);
        let range = ModelRange::new(ModelPos::new(n, 1), ModelPos::new(n, 8));
        let rects = snap.selection_rects(range);
        assert_eq!(rects.len(), 3, "one box per covered line");
        for (page, _) in &rects {
            assert_eq!(*page, 1);
        }
        for (_, rect) in &rects {
            assert_eq!(rect.size.height, Twip(LINE_H));
        }
        assert!(rects[0].1.origin.y.raw() < rects[1].1.origin.y.raw());
        assert!(rects[1].1.origin.y.raw() < rects[2].1.origin.y.raw());
        assert_eq!(rects[0].1.origin.x, Twip(MARGIN + ADV));
        assert_eq!(rects[0].1.right(), Twip(MARGIN + 3 * ADV));
        assert_eq!(rects[1].1.origin.x, Twip(MARGIN));
        assert_eq!(rects[1].1.right(), Twip(MARGIN + 3 * ADV));
        assert_eq!(rects[2].1.origin.x, Twip(MARGIN));
        assert_eq!(rects[2].1.right(), Twip(MARGIN + 2 * ADV));
    }

    #[test]
    fn rtl_run_resolves_left_and_right_clicks_to_logical_ends() {
        let frags = vec![rtl_para(1, 3)];
        let paginated = layout(&frags);
        let snap = LayoutSnapshot::new(&paginated);
        let n = node(1);
        let y = Twip(MARGIN + LINE_H / 2);

        let left_click = Point::new(Twip(MARGIN + 5), y);
        assert_eq!(
            snap.hit_test(1, left_click).unwrap().pos,
            ModelPos::new(n, 3),
            "a click at the visual left of an RTL run is the logical end"
        );
        let right_click = Point::new(Twip(MARGIN + 3 * ADV - 5), y);
        assert_eq!(
            snap.hit_test(1, right_click).unwrap().pos,
            ModelPos::new(n, 0),
            "a click at the visual right of an RTL run is the logical start"
        );
        let (_, rect) = snap.caret_rect(ModelPos::new(n, 3)).unwrap();
        assert_eq!(rect.origin.x, Twip(MARGIN));
    }

    #[test]
    fn vertical_navigation_preserves_the_x_column() {
        let frags = vec![ltr_para(1, &[3, 3, 3])];
        let paginated = layout(&frags);
        let snap = LayoutSnapshot::new(&paginated);
        let n = node(1);
        let start = ModelPos::new(n, 4);
        let up = snap.move_vertical(start, Direction::Up, None).unwrap();
        assert_eq!(up, ModelPos::new(n, 1), "up keeps the same visual column");
        let down = snap.move_vertical(start, Direction::Down, None).unwrap();
        assert_eq!(
            down,
            ModelPos::new(n, 7),
            "down keeps the same visual column"
        );
        assert!(
            snap.move_vertical(ModelPos::new(n, 0), Direction::Up, None)
                .is_none()
        );
    }

    #[test]
    fn vertical_navigation_crosses_a_page_boundary() {
        let frags: Vec<_> = (1..=55).map(|i| ltr_para(i, &[1])).collect();
        let paginated = layout(&frags);
        assert_eq!(paginated.page_count(), 2, "content spans two pages");
        let snap = LayoutSnapshot::new(&paginated);

        let last_on_page1 = ModelPos::new(node(54), 0);
        assert_eq!(snap.caret_rect(last_on_page1).unwrap().0, 1);

        let down = snap
            .move_vertical(last_on_page1, Direction::Down, None)
            .expect("there is a line below");
        assert_eq!(
            down.node,
            node(55),
            "moving down lands on page 2's paragraph"
        );
        assert_eq!(
            snap.caret_rect(down).unwrap().0,
            2,
            "the landed caret is on page 2"
        );
    }

    #[test]
    fn caret_rect_is_none_for_an_unknown_node() {
        let frags = vec![ltr_para(1, &[3])];
        let paginated = layout(&frags);
        let snap = LayoutSnapshot::new(&paginated);
        assert!(snap.caret_rect(ModelPos::new(node(999), 0)).is_none());
    }

    #[test]
    fn running_hit_test_resolves_a_point_in_the_header_band() {
        let mut paginated = layout(&[ltr_para(1, &[3])]);
        let header_node = node(77);
        paginated.pages[0].header.push(PlacedFragment {
            fragment: ltr_para(77, &[3]),
            rect: Rect::new(
                Point::new(Twip(MARGIN), Twip(120)),
                Size::new(Twip(5000), Twip(240)),
            ),
            section: None,
        });
        let snap = LayoutSnapshot::new(&paginated);

        let hit = snap
            .hit_test_running(1, Point::new(Twip(MARGIN), Twip(200)))
            .expect("the point is inside the header band");
        assert_eq!(hit.pos.node, header_node);
        assert_eq!(hit.band, RunningBand::Header);
    }

    #[test]
    fn running_content_does_not_change_body_hit_testing() {
        let mut paginated = layout(&[ltr_para(1, &[3])]);
        paginated.pages[0].header.push(PlacedFragment {
            fragment: ltr_para(77, &[3]),
            rect: Rect::new(
                Point::new(Twip(MARGIN), Twip(120)),
                Size::new(Twip(5000), Twip(240)),
            ),
            section: None,
        });
        let snap = LayoutSnapshot::new(&paginated);

        let hit = snap
            .hit_test(1, Point::new(Twip(MARGIN), Twip(200)))
            .expect("page has caret lines");
        assert_eq!(
            hit.pos.node,
            node(1),
            "the body walk still answers with body content"
        );
    }

    #[test]
    fn a_text_box_contributes_caret_geometry_and_hit_resolution() {
        let inner = node(88);
        let mut paginated = layout(&[ltr_para(1, &[3])]);
        let BlockFragment::Paragraph { lines, .. } = &mut paginated.pages[0].placed[0].fragment
        else {
            unreachable!("the fixture places a paragraph");
        };
        let BlockFragment::Paragraph {
            lines: inner_lines, ..
        } = ltr_para(88, &[3])
        else {
            unreachable!("ltr_para builds a paragraph");
        };
        lines.lines[0]
            .text_boxes
            .push(crate::docs::layout::text::InlineTextBox {
                origin: Point::new(Twip(200), Twip(0)),
                size: Size::new(Twip(3000), Twip(400)),
                blocks: vec![BlockFragment::Paragraph {
                    id: inner,
                    lines: inner_lines,
                    box_metrics: BoxMetrics::default(),
                    break_control: BreakControl::default(),
                    decor: crate::docs::layout::block::ParagraphDecor::default(),
                }],
                border: None,
                fill: None,
                content_layout: crate::docs::layout::text::TextBoxContentLayout::default(),
            });
        let snap = LayoutSnapshot::new(&paginated);

        assert!(
            snap.caret_rect(ModelPos::new(inner, 0)).is_some(),
            "a caret in the box has geometry, so it can be painted"
        );
        let hit = snap
            .hit_test_text_box(1, Point::new(Twip(MARGIN + 250), Twip(LINE_H / 2)))
            .expect("a point in the box resolves to its content");
        assert_eq!(hit.pos.node, inner);

        let body = snap
            .hit_test(1, Point::new(Twip(MARGIN), Twip(LINE_H / 2)))
            .expect("body hit");
        assert_eq!(body.pos.node, node(1));
    }

    #[test]
    fn caret_rect_resolves_a_position_inside_the_header() {
        let mut paginated = layout(&[ltr_para(1, &[3])]);
        paginated.pages[0].header.push(PlacedFragment {
            fragment: ltr_para(77, &[3]),
            rect: Rect::new(
                Point::new(Twip(MARGIN), Twip(120)),
                Size::new(Twip(5000), Twip(240)),
            ),
            section: None,
        });
        let snap = LayoutSnapshot::new(&paginated);

        let (page, rect) = snap
            .caret_rect(ModelPos::new(node(77), 0))
            .expect("the header position has caret geometry");
        assert_eq!(page, 1);
        assert_eq!(
            rect.origin.y,
            Twip(120),
            "the caret sits on the header line"
        );

        let (_, body_rect) = snap
            .caret_rect(ModelPos::new(node(1), 0))
            .expect("body caret still resolves");
        assert_ne!(body_rect.origin.y, Twip(120));
    }

    #[test]
    fn running_hit_test_outside_both_bands_is_none() {
        let paginated = layout(&[ltr_para(1, &[3])]);
        let snap = LayoutSnapshot::new(&paginated);
        assert!(
            snap.hit_test_running(1, Point::new(Twip(MARGIN), Twip(200)))
                .is_none(),
            "a page with no running content has no running hit"
        );
    }

    #[test]
    fn hit_test_on_an_empty_page_is_none() {
        let paginated = PaginatedLayout::default();
        let snap = LayoutSnapshot::new(&paginated);
        assert!(snap.hit_test(1, Point::default()).is_none());
    }

    #[test]
    fn nearest_fallback_skips_empty_paragraph_lines_when_content_exists() {
        let paginated = layout(&[ltr_para(1, &[0]), ltr_para(2, &[3])]);
        let snap = LayoutSnapshot::new(&paginated);
        let hit = snap
            .hit_test(1, Point::new(Twip(MARGIN), Twip(0)))
            .expect("page has caret lines");
        assert_eq!(hit.pos.node, node(2));
        assert_eq!(hit.zone, HitZone::Outside);
    }

    #[test]
    fn works_over_a_real_shaped_galley() {
        use crate::docs::layout::shape::ParleyShaper;
        use crate::docs::layout::text::{LineConstraints, LineShaper, StyledRun};

        let n = node(1);
        let range = ModelRange::new(ModelPos::new(n, 0), ModelPos::new(n, 11));
        let shaper = ParleyShaper::new();
        let run = StyledRun {
            text: "Hello world".into(),
            requested_family: None,
            requested_family_kind: None,
            font: FontId(0),
            size: Twip::from_points(11),
            character_scale_percent: 100,
            bold: false,
            italic: false,
            letter_spacing: Twip::ZERO,
            color: [0, 0, 0, 255],
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            baseline_shift: Twip::ZERO,
        };
        let shaped = shaper.shape_paragraph(&[run], LineConstraints::default(), range);
        let frag = BlockFragment::Paragraph {
            id: n,
            lines: shaped,
            box_metrics: BoxMetrics::default(),
            break_control: BreakControl::default(),
            decor: crate::docs::layout::block::ParagraphDecor::default(),
        };
        let paginated = layout(&[frag]);
        let snap = LayoutSnapshot::new(&paginated);

        let (page, rect) = snap.caret_rect(ModelPos::new(n, 0)).expect("a caret");
        let center = Point::new(rect.origin.x, Twip(rect.origin.y.raw() + LINE_H / 2));
        assert!(
            snap.hit_test(page, center).is_some(),
            "resolves a real galley"
        );
    }

    #[test]
    fn real_shaper_caret_round_trips_to_the_correct_byte() {
        use crate::docs::layout::shape::ParleyShaper;
        use crate::docs::layout::text::{LineConstraints, LineShaper, StyledRun};

        let n = node(1);
        let text = "Hello world";
        let range = ModelRange::new(ModelPos::new(n, 0), ModelPos::new(n, text.len() as u32));
        let shaper = ParleyShaper::new();
        let run = StyledRun {
            text: text.into(),
            requested_family: None,
            requested_family_kind: None,
            font: FontId(0),
            size: Twip::from_points(11),
            character_scale_percent: 100,
            bold: false,
            italic: false,
            letter_spacing: Twip::ZERO,
            color: [0, 0, 0, 255],
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            baseline_shift: Twip::ZERO,
        };
        let shaped = shaper.shape_paragraph(
            &[run],
            LineConstraints {
                max_width: Twip::from_points(500),
                ..LineConstraints::default()
            },
            range,
        );
        assert_eq!(shaped.lines.len(), 1, "the text fits on one line");
        assert_eq!(shaped.lines[0].range.start.offset, 0);
        assert_eq!(shaped.lines[0].range.end.offset, text.len() as u32);

        let frag = BlockFragment::Paragraph {
            id: n,
            lines: shaped,
            box_metrics: BoxMetrics::default(),
            break_control: BreakControl::default(),
            decor: crate::docs::layout::block::ParagraphDecor::default(),
        };
        let paginated = layout(&[frag]);
        let snap = LayoutSnapshot::new(&paginated);

        for off in [0u32, 1, 5, 6, 10, 11] {
            let pos = ModelPos::new(n, off);
            let (page, rect) = snap
                .caret_rect(pos)
                .unwrap_or_else(|| panic!("a caret for byte {off}"));
            let center = Point::new(rect.origin.x, Twip(rect.origin.y.raw() + LINE_H / 2));
            let hit = snap
                .hit_test(page, center)
                .unwrap_or_else(|| panic!("a hit for byte {off}"));
            assert_eq!(hit.pos, pos, "caret→hit round-trips at byte {off}");
        }
    }

    fn fielded_label_para(id: u64) -> BlockFragment {
        use crate::docs::layout::text::{FieldKind, FieldMarker, FieldStyle};
        let n = node(id);
        let label = GlyphRun {
            is_marker: false,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip(LINE_H),
            ascent: Twip(0),
            descent: Twip(0),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip::ZERO, Twip(LINE_H)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: (0..6)
                .map(|i| Glyph {
                    id: 1,
                    advance: Twip(ADV),
                    cluster: i,
                    is_whitespace: false,
                })
                .collect(),
        };
        let field = GlyphRun {
            is_marker: false,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip(LINE_H),
            ascent: Twip(0),
            descent: Twip(0),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip(6 * ADV), Twip(LINE_H)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: (0..5)
                .map(|_| Glyph {
                    id: 2,
                    advance: Twip(ADV),
                    cluster: 0,
                    is_whitespace: false,
                })
                .collect(),
        };
        let style = FieldStyle {
            font: FontId(0),
            size: Twip(LINE_H),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            bold: false,
            italic: false,
            letter_spacing: Twip::ZERO,
            decoration: Decoration::default(),
        };
        let line = Line {
            runs: vec![label, field],
            ascent: Twip(LINE_H),
            descent: Twip::ZERO,
            height: Twip(LINE_H),
            clip: false,
            range: ModelRange::new(ModelPos::new(n, 0), ModelPos::new(n, 6)),
            line_break: LineBreak::ParagraphEnd,
            page_break_after: false,
            bars: Vec::new(),
            images: Vec::new(),
            fields: vec![FieldMarker {
                kind: FieldKind::Passthrough,
                run: 1,
                base_x: Twip(6 * ADV),
                style,
                value: "     ".to_owned(),
            }],
            notes: Vec::new(),
            text_boxes: Vec::new(),
            rules: Vec::new(),
            tab_extents: Vec::new(),
            charts: Vec::new(),
        };
        BlockFragment::Paragraph {
            id: n,
            lines: LineLayout { lines: vec![line] },
            box_metrics: BoxMetrics::default(),
            break_control: BreakControl::default(),
            decor: crate::docs::layout::block::ParagraphDecor::default(),
        }
    }

    #[test]
    fn a_click_on_a_form_field_lands_past_the_label_not_the_paragraph_start() {
        let n = node(1);
        let paginated = layout(&[fielded_label_para(1)]);
        let snap = LayoutSnapshot::new(&paginated);
        let y = Twip(MARGIN + LINE_H / 2);

        let on_field = Point::new(Twip(MARGIN + 9 * ADV), y);
        let hit = snap.hit_test(1, on_field).expect("field click resolves");
        assert_eq!(
            hit.pos,
            ModelPos::new(n, 6),
            "a click on the form field lands past the label, not at the paragraph start"
        );

        let mut last_x = i32::MIN;
        for off in 0u32..=6 {
            let pos = ModelPos::new(n, off);
            let (page, rect) = snap
                .caret_rect(pos)
                .unwrap_or_else(|| panic!("a caret for offset {off}"));
            let center = Point::new(rect.origin.x, Twip(rect.origin.y.raw() + LINE_H / 2));
            assert_eq!(
                snap.hit_test(page, center).unwrap().pos,
                pos,
                "offset {off} round-trips caret→hit"
            );
            let x = rect.origin.x.raw();
            assert!(
                x >= last_x,
                "caret x is monotonic across offsets (offset {off})"
            );
            last_x = x;
        }
    }

    #[test]
    fn down_in_a_table_moves_down_the_column_not_across_the_row() {
        use crate::docs::layout::block::{
            CellBorders, CellContentMargins, CellFragment, CellVAlign, CellVerticalMerge,
        };
        let cell = |id: u64, x: i32, width: i32, para: u64| CellFragment {
            rotation: None,
            id: node(id),
            grid_span: 1,
            x: Twip(x),
            width: Twip(width),
            cell_spacing: Default::default(),
            blocks: vec![ltr_para(para, &[1])],
            margins: CellContentMargins::default(),
            vertical_alignment: CellVAlign::Top,
            vertical_merge: CellVerticalMerge::None,
            borders: CellBorders::default(),
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading: None,
        };
        let row = |id: u64, left: u64, right: u64| BlockFragment::TableRow {
            id: node(id),
            table: node(20),
            cells: vec![cell(id + 1, 0, 3000, left), cell(id + 2, 3000, 3000, right)],
            height: Twip(500),
            can_split: false,
            header: false,
            merge_keep_next: false,
            clip: false,
        };

        let paginated = layout(&[row(10, 100, 200), row(30, 300, 400)]);
        let snap = LayoutSnapshot::new(&paginated);

        let from_top_left = ModelPos::new(node(100), 0);
        let down = snap
            .move_vertical(from_top_left, Direction::Down, None)
            .expect("there is a row below");
        assert_eq!(
            down.node,
            node(300),
            "Down from the top-left cell lands in the cell BELOW it, not the one beside it"
        );

        let up = snap
            .move_vertical(down, Direction::Up, None)
            .expect("there is a row above");
        assert_eq!(up.node, node(100), "Up returns to the same column");

        let from_top_right = ModelPos::new(node(200), 0);
        let down_right = snap
            .move_vertical(from_top_right, Direction::Down, None)
            .expect("there is a row below");
        assert_eq!(
            down_right.node,
            node(400),
            "the right column moves down too"
        );
    }

    #[test]
    fn vertical_motion_enters_a_table_beside_the_caret_column() {
        use crate::docs::layout::block::{
            CellBorders, CellContentMargins, CellFragment, CellVAlign, CellVerticalMerge,
        };
        let cell = |id: u64, x: i32, width: i32, para: u64| CellFragment {
            rotation: None,
            id: node(id),
            grid_span: 1,
            x: Twip(x),
            width: Twip(width),
            cell_spacing: Default::default(),
            blocks: vec![ltr_para(para, &[1])],
            margins: CellContentMargins::default(),
            vertical_alignment: CellVAlign::Top,
            vertical_merge: CellVerticalMerge::None,
            borders: CellBorders::default(),
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading: None,
        };
        let row = BlockFragment::TableRow {
            id: node(10),
            table: node(20),
            cells: vec![cell(11, 2000, 2000, 300), cell(12, 4000, 2000, 400)],
            height: Twip(500),
            can_split: false,
            header: false,
            merge_keep_next: false,
            clip: false,
        };
        let paginated = layout(&[ltr_para(100, &[1]), row, ltr_para(500, &[1])]);
        let snap = LayoutSnapshot::new(&paginated);

        let down = snap
            .move_vertical(ModelPos::new(node(100), 0), Direction::Down, None)
            .expect("there is a line below");
        assert_eq!(
            down.node,
            node(300),
            "Down enters the table's row, at the cell nearest the caret's column"
        );
        let up = snap
            .move_vertical(ModelPos::new(node(500), 0), Direction::Up, None)
            .expect("there is a line above");
        assert_eq!(
            up.node,
            node(300),
            "Up from below enters the table's row too"
        );
        let through = snap
            .move_vertical(down, Direction::Down, Some(Twip(MARGIN)))
            .expect("there is a line below the table");
        assert_eq!(through.node, node(500));
    }

    #[test]
    fn hit_testing_a_page_does_not_walk_the_whole_document() {
        let fragments: Vec<BlockFragment> =
            (0..120).map(|i| ltr_para(1_000 + i, &[8, 8, 8])).collect();
        let layout = paginate(&fragments, &letter_config());
        assert!(
            layout.page_count() > 5,
            "the fixture must span many pages, got {}",
            layout.page_count()
        );
        let snapshot = LayoutSnapshot::new(&layout);

        let whole = snapshot.line_boxes().len();
        let one_page = snapshot.line_boxes_on(1).len();
        assert!(one_page > 0, "page 1 has lines, or this proves nothing");
        assert!(
            one_page * 4 < whole,
            "the per-page walk must be far smaller than the document walk \
             ({one_page} vs {whole})"
        );

        let filtered: Vec<_> = snapshot
            .line_boxes()
            .into_iter()
            .filter(|lb| lb.page == 1)
            .map(|lb| (lb.left, lb.top))
            .collect();
        let direct: Vec<_> = snapshot
            .line_boxes_on(1)
            .into_iter()
            .map(|lb| (lb.left, lb.top))
            .collect();
        assert_eq!(direct, filtered, "the per-page walk finds the same lines");
    }
    #[test]
    fn caret_takes_the_metrics_of_the_run_it_sits_in() {
        let small = GlyphRun {
            is_marker: false,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip(240),
            ascent: Twip(200),
            descent: Twip(40),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip::ZERO, Twip(560)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: vec![Glyph {
                id: 1,
                advance: Twip(120),
                cluster: 0,
                is_whitespace: false,
            }],
        };
        let large = GlyphRun {
            size: Twip(560),
            ascent: Twip(480),
            descent: Twip(80),
            origin: Point::new(Twip(120), Twip(560)),
            glyphs: vec![Glyph {
                id: 2,
                advance: Twip(300),
                cluster: 1,
                is_whitespace: false,
            }],
            ..small.clone()
        };
        let line = Line {
            ascent: Twip(480),
            descent: Twip(80),
            height: Twip(700),
            runs: vec![small.clone(), large.clone()],
            clip: false,
            range: ModelRange::new(ModelPos::new(node(1), 0), ModelPos::new(node(1), 2)),
            line_break: LineBreak::ParagraphEnd,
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

        assert_eq!(
            shaped_run_at(&line, 0).map(|r| (r.ascent, r.descent)),
            Some((Twip(200), Twip(40)))
        );
        assert_eq!(
            shaped_run_at(&line, 1).map(|r| (r.ascent, r.descent)),
            Some((Twip(480), Twip(80)))
        );
        assert_eq!(
            shaped_run_at(&line, 2).map(|r| (r.ascent, r.descent)),
            Some((Twip(480), Twip(80)))
        );
    }

    #[test]
    fn caret_rect_height_follows_the_run_on_a_mixed_size_line() {
        let small = GlyphRun {
            is_marker: false,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip(240),
            ascent: Twip(200),
            descent: Twip(40),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip::ZERO, Twip(480)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: vec![Glyph {
                id: 1,
                advance: Twip(120),
                cluster: 0,
                is_whitespace: false,
            }],
        };
        let large = GlyphRun {
            size: Twip(560),
            ascent: Twip(480),
            descent: Twip(80),
            origin: Point::new(Twip(120), Twip(480)),
            glyphs: vec![Glyph {
                id: 2,
                advance: Twip(300),
                cluster: 1,
                is_whitespace: false,
            }],
            ..small.clone()
        };
        let id = node(1);
        let line = Line {
            ascent: Twip(480),
            descent: Twip(80),
            height: Twip(700),
            runs: vec![small, large],
            clip: false,
            range: ModelRange::new(ModelPos::new(id, 0), ModelPos::new(id, 2)),
            line_break: LineBreak::ParagraphEnd,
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
        let fragment = BlockFragment::Paragraph {
            id,
            lines: LineLayout { lines: vec![line] },
            box_metrics: BoxMetrics::default(),
            break_control: BreakControl::default(),
            decor: crate::docs::layout::block::ParagraphDecor::default(),
        };
        let paginated = layout(&[fragment]);
        let snapshot = LayoutSnapshot::new(&paginated);

        let in_small = snapshot
            .caret_rect_on(ModelPos::new(id, 0), None)
            .expect("caret in the small run");
        let in_large = snapshot
            .caret_rect_on(ModelPos::new(id, 2), None)
            .expect("caret in the large run");

        assert_eq!(
            in_small.1.size.height,
            Twip(240),
            "caret took the line's height"
        );
        assert_eq!(in_large.1.size.height, Twip(560));
        assert_eq!(
            in_small.1.origin.y + in_small.1.size.height - Twip(40),
            in_large.1.origin.y + in_large.1.size.height - Twip(80),
        );
    }

    #[test]
    fn caret_falls_back_to_the_line_when_a_run_has_no_metrics() {
        let bare = GlyphRun {
            is_marker: false,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip(240),
            ascent: Twip(0),
            descent: Twip(0),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip::ZERO, Twip(240)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: vec![Glyph {
                id: 1,
                advance: Twip(120),
                cluster: 0,
                is_whitespace: false,
            }],
        };
        let line = Line {
            ascent: Twip(200),
            descent: Twip(40),
            height: Twip(280),
            runs: vec![bare],
            clip: false,
            range: ModelRange::new(ModelPos::new(node(1), 0), ModelPos::new(node(1), 1)),
            line_break: LineBreak::ParagraphEnd,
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
        assert!(
            shaped_run_at(&line, 0).is_none(),
            "a zero-metrics run must not be offered as the run at an offset — the \
             caller's job is then to defer to the line, and a run answered here \
             would give the caret a height of zero"
        );
        assert_eq!((line.ascent, line.descent), (Twip(200), Twip(40)));
    }

    fn marker_run(glyphs: u32, x: i32) -> GlyphRun {
        GlyphRun {
            is_marker: true,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip(240),
            ascent: Twip(0),
            descent: Twip(0),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip(x), Twip(240)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: (0..glyphs)
                .map(|_| Glyph {
                    id: 1,
                    advance: Twip(100),
                    cluster: 0,
                    is_whitespace: false,
                })
                .collect(),
        }
    }

    #[test]
    fn a_list_markers_glyphs_contribute_no_caret_stops() {
        let mut para = ltr_para(100, &[6]);
        let BlockFragment::Paragraph { lines, .. } = &mut para else {
            panic!("paragraph");
        };
        let line = lines.lines.first_mut().expect("one line");
        let mut runs = vec![marker_run(4, -400)];
        runs.append(&mut line.runs);
        line.runs = runs;

        let stops = stops_for(line, Twip::ZERO);

        assert!(
            stops.iter().all(|stop| stop.offset <= 6),
            "a caret stop resolved past the line's text: {stops:?}",
        );
        let at_zero = stops.iter().filter(|stop| stop.offset == 0).count();
        assert_eq!(
            at_zero, 1,
            "offset 0 must have exactly ONE stop; the marker's {} glyphs were \
             each contributing their own, which is what made the first \
             characters of a list item unreachable. Stops: {stops:?}",
            4,
        );
    }
}

#[cfg(test)]
mod table_chrome_tests {
    use super::*;
    use crate::docs::layout::block::{
        BoxMetrics, BreakControl, CellBorders, CellContentMargins, CellFragment, CellVAlign,
        CellVerticalMerge, ParagraphDecor,
    };
    use crate::docs::layout::paginate::{PageConfig, paginate};
    use crate::docs::layout::text::{
        Decoration, FontId, Glyph, GlyphRun, Line, LineBreak, LineLayout,
    };
    use crate::docs::model::v1::SectionId;

    const ROW_H: i32 = 300;
    const COL_W: i32 = 1_500;
    const MARGIN: i32 = 1_440;

    fn node(id: u64) -> NodeId {
        NodeId::from_parts(id, 1).unwrap()
    }

    fn letter_config() -> PageConfig {
        PageConfig {
            section: SectionId::new(node(9)),
            page_size: Size::new(Twip(12_240), Twip(15_840)),
            margin_top: Twip(MARGIN),
            margin_bottom: Twip(MARGIN),
            margin_start: Twip(MARGIN),
            margin_end: Twip(MARGIN),
            header_distance: Twip(720),
            footer_distance: Twip(720),
            header_height: Twip::ZERO,
            footer_height: Twip::ZERO,
        }
    }

    fn para(id: u64) -> BlockFragment {
        BlockFragment::Paragraph {
            id: node(id),
            lines: LineLayout {
                lines: vec![Line {
                    runs: vec![GlyphRun {
                        is_marker: false,
                        is_leader: false,
                        node: None,
                        font: FontId(0),
                        size: Twip(200),
                        ascent: Twip(0),
                        descent: Twip(0),
                        character_scale_percent: 100,
                        color: [0, 0, 0, 255],
                        origin: Point::new(Twip::ZERO, Twip(200)),
                        bidi_level: 0,
                        decoration: Decoration::default(),
                        highlight: None,
                        shading: None,
                        glyphs: vec![Glyph {
                            id: 1,
                            advance: Twip(100),
                            cluster: 0,
                            is_whitespace: false,
                        }],
                    }],
                    ascent: Twip(200),
                    descent: Twip::ZERO,
                    height: Twip(200),
                    clip: false,
                    range: ModelRange::new(ModelPos::new(node(id), 0), ModelPos::new(node(id), 1)),
                    line_break: LineBreak::ParagraphEnd,
                    page_break_after: false,
                    bars: Vec::new(),
                    images: Vec::new(),
                    fields: Vec::new(),
                    notes: Vec::new(),
                    text_boxes: Vec::new(),
                    rules: Vec::new(),
                    tab_extents: Vec::new(),
                    charts: Vec::new(),
                }],
            },
            box_metrics: BoxMetrics::default(),
            break_control: BreakControl::default(),
            decor: ParagraphDecor::default(),
        }
    }

    fn grid(rows: usize, columns: usize) -> Vec<BlockFragment> {
        (0..rows)
            .map(|r| {
                let cells = (0..columns)
                    .map(|c| {
                        let seq = (r * columns + c) as u64;
                        CellFragment {
                            rotation: None,
                            id: node(100_000 + seq),
                            grid_span: 1,
                            x: Twip(COL_W * c as i32),
                            width: Twip(COL_W),
                            cell_spacing: Default::default(),
                            blocks: vec![para(200_000 + seq)],
                            margins: CellContentMargins::default(),
                            vertical_alignment: CellVAlign::Top,
                            vertical_merge: CellVerticalMerge::None,
                            borders: CellBorders::default(),
                            border_reserve: crate::docs::layout::block::CellBorderReserve::default(
                            ),
                            table_borders: CellBorders::default(),
                            shading: None,
                        }
                    })
                    .collect();
                BlockFragment::TableRow {
                    id: node(1_000 + r as u64),
                    table: node(7),
                    cells,
                    height: Twip(ROW_H),
                    can_split: false,
                    header: false,
                    merge_keep_next: false,
                    clip: false,
                }
            })
            .collect()
    }

    #[test]
    fn chrome_reports_column_and_row_boundaries_with_anchors() {
        let paginated = paginate(&grid(3, 4), &letter_config());
        let snap = LayoutSnapshot::new(&paginated);
        let chrome = snap.table_chrome_on_page(1);
        assert_eq!(chrome.len(), 1, "one table on the page");
        let table = &chrome[0];
        assert_eq!(table.table, node(7));
        assert_eq!((table.rows, table.columns), (3, 4));

        assert_eq!(table.column_edges.len(), 4);
        for (i, edge) in table.column_edges.iter().enumerate() {
            assert_eq!(edge.index, i as u32);
            assert_eq!(
                edge.x.raw(),
                MARGIN + COL_W * (i as i32 + 1),
                "column {i}'s trailing border"
            );
            assert_eq!(edge.outer, i == 3, "only the last column edge is outer");
            assert_eq!(edge.length.raw(), ROW_H * 3, "the guide spans the table");
            assert_eq!(edge.extent.raw(), COL_W);
        }

        assert_eq!(table.row_edges.len(), 3);
        for (i, edge) in table.row_edges.iter().enumerate() {
            assert_eq!(edge.index, i as u32);
            assert_eq!(
                edge.y.raw(),
                MARGIN + ROW_H * (i as i32 + 1),
                "row {i}'s bottom border"
            );
            assert_eq!(edge.outer, i == 2);
            assert_eq!(edge.extent.raw(), ROW_H, "the row's painted height");
            assert_eq!(edge.length.raw(), COL_W * 4, "the guide spans the table");
            assert_eq!(
                edge.anchor,
                node(200_000 + (i * 4) as u64),
                "the anchor is a paragraph in row {i}"
            );
        }
    }

    #[allow(clippy::print_stderr)]
    #[test]
    fn chrome_cost_doubles_with_the_table_where_the_per_cell_route_squared() {
        let per_cell = |rows: usize| {
            let paginated = paginate(&grid(rows, 4), &letter_config());
            let snap = LayoutSnapshot::new(&paginated);
            reset_fragment_visits();
            for r in 0..rows {
                for c in 0..3 {
                    let _ = snap.cell_rect(node(200_000 + (r * 4 + c) as u64));
                }
            }
            fragment_visits()
        };
        let page_walk = |rows: usize| {
            let paginated = paginate(&grid(rows, 4), &letter_config());
            let snap = LayoutSnapshot::new(&paginated);
            reset_fragment_visits();
            let chrome = snap.table_chrome_on_page(1);
            assert_eq!(chrome.len(), 1, "the {rows}-row table is on page 1");
            fragment_visits()
        };

        let (old_n, old_2n) = (per_cell(8), per_cell(16));
        let (new_n, new_2n) = (page_walk(8), page_walk(16));
        let old_ratio = old_2n as f64 / old_n as f64;
        let new_ratio = new_2n as f64 / new_n as f64;
        eprintln!(
            "TABLE_CHROME_FRAGMENT_VISITS per-cell 8 rows={old_n} 16 rows={old_2n} \
             ratio={old_ratio:.2} | page-walk 8 rows={new_n} 16 rows={new_2n} ratio={new_ratio:.2}"
        );

        assert!(
            old_ratio > 3.0,
            "the per-cell route is quadratic in the row count — that is the defect \
             being fixed, and if this stops holding, the comparison below is \
             measuring nothing (ratio {old_ratio:.2}: {old_n} -> {old_2n})"
        );
        assert!(
            new_ratio < 2.6,
            "doubling the rows must roughly double the work, not square it \
             (ratio {new_ratio:.2}: {new_n} -> {new_2n})"
        );
        assert!(
            new_2n < old_2n / 4,
            "the page walk must be dramatically cheaper than the per-cell route at \
             the same size ({new_2n} vs {old_2n})"
        );
    }

    #[test]
    fn chrome_reports_the_free_space_above_and_before_a_table() {
        let paginated = paginate(&grid(2, 3), &letter_config());
        let chrome = LayoutSnapshot::new(&paginated).table_chrome_on_page(1);
        assert_eq!(
            chrome[0].clear_above.raw(),
            MARGIN,
            "first on the page: the top margin"
        );
        assert_eq!(
            chrome[0].clear_before.raw(),
            MARGIN,
            "nothing beside it: the left margin"
        );

        let mut blocks = vec![para(50)];
        blocks.extend(grid(2, 3));
        let paginated = paginate(&blocks, &letter_config());
        let chrome = LayoutSnapshot::new(&paginated).table_chrome_on_page(1);
        assert_eq!(
            chrome[0].rect.origin.y.raw(),
            MARGIN + 200,
            "below the 200-twip line"
        );
        assert_eq!(
            chrome[0].clear_above.raw(),
            0,
            "the line above ends on the table's top border"
        );
        assert_eq!(
            chrome[0].clear_before.raw(),
            MARGIN,
            "the line above is not beside the table"
        );
    }

    #[test]
    fn a_nested_table_is_reported_as_its_own_table() {
        let mut outer = grid(1, 2);
        let BlockFragment::TableRow { cells, .. } = &mut outer[0] else {
            unreachable!("grid emits table rows");
        };
        cells[0].blocks = vec![BlockFragment::TableRow {
            id: node(5_000),
            table: node(77),
            cells: vec![CellFragment {
                rotation: None,
                id: node(5_001),
                grid_span: 1,
                x: Twip::ZERO,
                width: Twip(600),
                cell_spacing: Default::default(),
                blocks: vec![para(900_001)],
                margins: CellContentMargins::default(),
                vertical_alignment: CellVAlign::Top,
                vertical_merge: CellVerticalMerge::None,
                borders: CellBorders::default(),
                border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
                table_borders: CellBorders::default(),
                shading: None,
            }],
            height: Twip(200),
            can_split: false,
            header: false,
            merge_keep_next: false,
            clip: false,
        }];
        let paginated = paginate(&outer, &letter_config());
        let snap = LayoutSnapshot::new(&paginated);
        let chrome = snap.table_chrome_on_page(1);
        let tables: Vec<NodeId> = chrome.iter().map(|c| c.table).collect();
        assert!(
            tables.contains(&node(77)) && tables.contains(&node(7)),
            "both the host and the nested table are reported: {tables:?}"
        );
    }
}
