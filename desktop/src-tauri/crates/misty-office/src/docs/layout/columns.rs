use crate::docs::model::NodeId;
use crate::docs::model::v1::{SectionBoundary, SectionColumns};

use crate::docs::layout::block::{
    BlockFragment, BoxMetrics, BreakControl, CellFragment, ParagraphDecor,
};
use crate::docs::layout::page::{
    ColumnSeparator, FlowPos, FlowSpan, Page, PaginatedLayout, PlacedFragment,
};
use crate::docs::layout::paginate::{
    PageConfig, build_blank_page, build_page, make_row_chunk, slice_paragraph, split_cells,
};
use crate::docs::layout::text::LineLayout;
use crate::docs::layout::units::{Point, Rect, Size, Twip};

const MIN_WIDOW_ORPHAN: usize = 2;

const DEFAULT_COLUMN_SPACE: i32 = 720;

#[derive(Clone, Copy, Debug)]
struct ColumnGeom {
    x: Twip,
    width: Twip,
}

#[derive(Clone, Debug)]
pub struct ColumnLayout {
    columns: Vec<ColumnGeom>,
    separator: bool,
}

impl ColumnLayout {
    #[must_use]
    pub fn single(content: Rect) -> Self {
        Self {
            columns: vec![ColumnGeom {
                x: content.origin.x,
                width: content.size.width,
            }],
            separator: false,
        }
    }

    #[must_use]
    pub fn flow_width(&self) -> Twip {
        self.columns
            .iter()
            .map(|c| c.width)
            .max_by_key(|w| w.raw())
            .unwrap_or(Twip::ZERO)
    }

    #[must_use]
    pub(crate) fn flow_widths(&self) -> Vec<Twip> {
        self.columns.iter().map(|column| column.width).collect()
    }

    #[must_use]
    pub(crate) fn has_unequal_widths(&self) -> bool {
        self.columns.first().is_some_and(|first| {
            self.columns
                .iter()
                .any(|column| column.width != first.width)
        })
    }
}

#[must_use]
pub fn column_layout(columns: &SectionColumns, content: Rect) -> ColumnLayout {
    let n = (columns.count.max(1)) as i32;
    let separator = columns.separator.unwrap_or(false);
    if n <= 1 {
        return ColumnLayout {
            columns: vec![ColumnGeom {
                x: content.origin.x,
                width: content.size.width,
            }],
            separator,
        };
    }
    if !columns.columns.is_empty() && columns.equal_width != Some(true) {
        return unequal_layout(columns, content, separator);
    }
    let space = columns.space_twips.unwrap_or(DEFAULT_COLUMN_SPACE).max(0);
    let total_gap = space * (n - 1);
    let col_w = ((content.size.width.raw() - total_gap) / n).max(1);
    let geoms = (0..n)
        .map(|i| ColumnGeom {
            x: Twip(content.origin.x.raw() + i * (col_w + space)),
            width: Twip(col_w),
        })
        .collect();
    ColumnLayout {
        columns: geoms,
        separator,
    }
}

fn unequal_layout(columns: &SectionColumns, content: Rect, separator: bool) -> ColumnLayout {
    let default_gap = columns.space_twips.unwrap_or(DEFAULT_COLUMN_SPACE).max(0);
    let last = columns.columns.len().saturating_sub(1);
    let mut x = content.origin.x.raw();
    let mut geoms = Vec::with_capacity(columns.columns.len());
    for (i, def) in columns.columns.iter().enumerate() {
        let width = def.width_twips.max(1);
        geoms.push(ColumnGeom {
            x: Twip(x),
            width: Twip(width),
        });
        if i < last {
            let gap = def.space_twips.unwrap_or(default_gap).max(0);
            x += width + gap;
        }
    }
    ColumnLayout {
        columns: geoms,
        separator,
    }
}

#[derive(Clone, Debug)]
pub struct SectionRun {
    pub config: PageConfig,
    pub layout: ColumnLayout,
    pub galley: Vec<BlockFragment>,
    pub column_galleys: Vec<Vec<BlockFragment>>,
    pub starts_new_page: bool,
    pub start_parity: Option<PageParity>,
    pub mirror_margins: bool,
}

impl SectionRun {
    fn galley_for_column(&self, column: usize) -> &[BlockFragment] {
        self.column_galleys
            .get(column)
            .filter(|galley| galley.len() == self.galley.len())
            .map_or(self.galley.as_slice(), Vec::as_slice)
    }

    fn fragment_for_column(&self, column: usize, index: usize) -> &BlockFragment {
        &self.galley_for_column(column)[index]
    }
}

#[must_use]
pub fn section_starts_new_page(section: &SectionBoundary) -> bool {
    use crate::docs::model::v1::SectionType;
    !matches!(
        section.section_type,
        Some(SectionType::Continuous | SectionType::NextColumn)
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageParity {
    Even,
    Odd,
}

impl PageParity {
    #[must_use]
    pub fn matches(self, number: u32) -> bool {
        match self {
            Self::Even => number.is_multiple_of(2),
            Self::Odd => !number.is_multiple_of(2),
        }
    }
}

#[must_use]
pub fn section_start_parity(section: &SectionBoundary) -> Option<PageParity> {
    use crate::docs::model::v1::SectionType;
    match section.section_type {
        Some(SectionType::EvenPage) => Some(PageParity::Even),
        Some(SectionType::OddPage) => Some(PageParity::Odd),
        Some(SectionType::NextPage | SectionType::Continuous | SectionType::NextColumn) | None => {
            None
        }
    }
}

#[must_use]
pub fn paginate_columns(runs: &[SectionRun]) -> PaginatedLayout {
    paginate_columns_with_reservations(runs, &[])
}

#[must_use]
pub(crate) fn paginate_columns_with_reservations(
    runs: &[SectionRun],
    reservations: &[Twip],
) -> PaginatedLayout {
    let mut p = ColPaginator::new(reservations);
    for (index, run) in runs.iter().enumerate() {
        if index + 1 < runs.len() && run.layout.columns.len() > 1 {
            p.run_balanced_section(run);
        } else {
            p.run_section(run);
        }
    }
    p.flush_page();
    PaginatedLayout { pages: p.pages }
}

#[derive(Clone)]
struct ColPaginator {
    pages: Vec<Page>,
    page_offset: usize,
    balance_bottom: Option<(usize, Twip)>,
    #[cfg(test)]
    balance_trials: usize,
    placed: Vec<PlacedFragment>,
    config: PageConfig,
    mirror_margins: bool,
    content: Rect,
    columns: Vec<ColumnGeom>,
    separator: bool,
    page_separators: Vec<ColumnSeparator>,
    col: usize,
    band_top: Twip,
    y: Twip,
    page_max_y: Twip,
    base: u32,
    next_base: u32,
    at: FlowPos,
    page_start: FlowPos,
    reservations: Vec<Twip>,
}

impl ColPaginator {
    fn new(reservations: &[Twip]) -> Self {
        Self {
            pages: Vec::new(),
            page_offset: 0,
            balance_bottom: None,
            #[cfg(test)]
            balance_trials: 0,
            placed: Vec::new(),
            config: PageConfig {
                section: crate::docs::model::v1::SectionId::new(NodeId::from_parts(1, 1).unwrap()),
                page_size: Size::new(Twip(12_240), Twip(15_840)),
                margin_top: Twip(1_440),
                margin_bottom: Twip(1_440),
                margin_start: Twip(1_440),
                margin_end: Twip(1_440),
                header_distance: Twip(720),
                footer_distance: Twip(720),
                header_height: Twip::ZERO,
                footer_height: Twip::ZERO,
            },
            mirror_margins: false,
            content: Rect::new(
                Point::new(Twip::ZERO, Twip::ZERO),
                Size::new(Twip::ZERO, Twip::ZERO),
            ),
            columns: Vec::new(),
            separator: false,
            page_separators: Vec::new(),
            col: 0,
            band_top: Twip::ZERO,
            y: Twip::ZERO,
            page_max_y: Twip::ZERO,
            base: 0,
            next_base: 0,
            at: FlowPos::at(0),
            page_start: FlowPos::at(0),
            reservations: reservations.to_vec(),
        }
    }

    fn page_index(&self) -> usize {
        self.page_offset + self.pages.len()
    }

    fn run_balanced_section(&mut self, run: &SectionRun) {
        let mut prefix = std::mem::take(&mut self.pages);
        if let Some(anchor) = prefix.pop() {
            self.pages.push(anchor);
        }
        let prefix_offset = self.page_offset;
        self.page_offset += prefix.len();
        let before = self.clone();
        self.run_section(run);
        let last_page = self.page_index();
        let has_manual_break = self.placed.iter().any(|placed| match &placed.fragment {
            BlockFragment::Paragraph {
                lines,
                break_control,
                ..
            } => {
                break_control.page_break_before
                    || lines.lines.iter().any(|line| line.page_break_after)
            }
            _ => false,
        });
        if !self.placed.is_empty() && !has_manual_break {
            let mut low = self.band_top.raw().saturating_add(1);
            let mut high = self.page_max_y.raw().min(self.content.bottom().raw());
            for _ in 0..31 {
                if low >= high {
                    break;
                }
                let target = low + (high - low) / 2;
                let mut trial = before.clone();
                trial.balance_bottom = Some((last_page, Twip(target)));
                trial.run_section(run);
                #[cfg(test)]
                {
                    self.balance_trials += 1;
                }
                if trial.page_index() == last_page
                    && !trial.placed.is_empty()
                    && trial.page_max_y.raw() <= target
                {
                    high = target;
                    #[cfg(test)]
                    {
                        trial.balance_trials = self.balance_trials;
                    }
                    *self = trial;
                } else {
                    low = target.saturating_add(1);
                }
            }
        }
        self.balance_bottom = None;
        self.content = self.current_content_area();
        let produced = std::mem::replace(&mut self.pages, prefix);
        self.pages.extend(produced);
        self.page_offset = prefix_offset;
    }

    fn run_section(&mut self, run: &SectionRun) {
        self.base = self.next_base;
        self.next_base += run.galley.len() as u32;
        self.at = FlowPos::at(self.base);

        if run.starts_new_page && !self.placed.is_empty() {
            self.flush_page();
        } else if !self.placed.is_empty() {
            self.close_band(self.page_max_y);
        }
        if let Some(parity) = run.start_parity {
            self.pad_to_parity(parity);
        }

        self.config = run.config;
        self.mirror_margins = run.mirror_margins;
        self.content = self.current_content_area();
        self.columns = run.layout.columns.clone();
        self.separator = run.layout.separator;
        self.band_top = if self.placed.is_empty() {
            self.content.origin.y
        } else {
            self.page_max_y.max(self.content.origin.y)
        };
        if self.band_top.raw() >= self.content.bottom().raw() {
            self.flush_page();
            self.band_top = self.content.origin.y;
        }
        self.col = 0;
        self.y = self.band_top;

        let mut i = 0;
        while i < run.galley.len() {
            let frags = run.galley_for_column(self.col);
            let mut j = i;
            while j < frags.len() && frags[j].break_control().keep_next {
                j += 1;
            }
            j = (j + 1).min(frags.len());
            if let Some(k) = frags[i..j]
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, f)| f.break_control().page_break_before)
                .map(|(k, _)| k)
            {
                j = i + k;
            }
            let group = &frags[i..j];
            let group_h = crate::docs::layout::paginate::keep_group_height(group);
            let col_full = self.content.size.height.raw();
            let group_fits_col = group_h <= col_full;
            let is_keep_group = group.len() > 1 || group[0].break_control().keep_lines;
            let forced = group[0].break_control().page_break_before;
            let doesnt_fit_here = self.y.raw() + group_h > self.content.bottom().raw();

            if !self.at_page_start() {
                if forced {
                    self.new_page();
                } else if is_keep_group && group_fits_col && doesnt_fit_here {
                    self.advance();
                }
            }

            let allow_split = !is_keep_group || !group_fits_col;
            let last = group.len() - 1;
            let chained_tail = last > 0;
            if chained_tail && group_fits_col && !self.at_column_start() {
                let chain_h: i32 = group[..last].iter().map(|f| f.height().raw()).sum();
                let tail_top = self.y + Twip(chain_h);
                if self.would_advance_whole(run, i + last, &group[last], tail_top) {
                    self.advance();
                }
            }
            for offset in 0..group.len() {
                let tail = chained_tail && offset == last;
                self.place(run, i + offset, allow_split || tail, !tail);
            }
            i = j;
        }
    }

    fn pad_to_parity(&mut self, parity: PageParity) {
        debug_assert!(self.placed.is_empty(), "parity pad with an open page");
        let Some(anchor) = self.pages.last().map(|page| page.end) else {
            return;
        };
        let next_number = self.page_index() as u32 + 1;
        if parity.matches(next_number) {
            return;
        }
        let flow = FlowSpan {
            start: self.at,
            end: self.at,
        };
        let content = self.current_content_area();
        let page = build_blank_page(self.page_index(), &self.config, content, flow, anchor);
        self.pages.push(page);
        self.page_separators.clear();
        self.reset_to_fresh_page();
    }

    fn building_verso(&self) -> bool {
        self.mirror_margins && (self.page_index() as u32 + 1).is_multiple_of(2)
    }

    fn x_shift(&self) -> Twip {
        self.content.origin.x - self.config.content_area().origin.x
    }

    fn at_page_start(&self) -> bool {
        self.placed.is_empty() && self.col == 0 && self.y.raw() == self.content.origin.y.raw()
    }

    fn at_column_start(&self) -> bool {
        self.y.raw() == self.band_top.raw()
    }

    fn column(&self) -> ColumnGeom {
        self.columns[self.col.min(self.columns.len().saturating_sub(1))]
    }

    fn remaining(&self) -> i32 {
        self.content.bottom().raw() - self.y.raw()
    }

    fn advance(&mut self) {
        self.page_max_y = Twip(self.page_max_y.raw().max(self.y.raw()));
        if self.col + 1 < self.columns.len() {
            self.col += 1;
            self.y = self.band_top;
        } else {
            self.flush_page();
        }
    }

    fn new_page(&mut self) {
        self.flush_page();
    }

    fn would_advance_whole(
        &self,
        run: &SectionRun,
        idx: usize,
        fragment: &BlockFragment,
        y: Twip,
    ) -> bool {
        let next_col = if self.col + 1 < self.columns.len() {
            self.col + 1
        } else {
            0
        };
        let next_capacity = if self.col + 1 < self.columns.len() {
            self.content.bottom() - self.band_top
        } else {
            self.content.size.height
        };
        matches!(
            fragment,
            BlockFragment::Paragraph {
                lines,
                break_control,
                ..
            } if y.raw() != self.band_top.raw()
                && !break_control.keep_lines
                && lines.lines.len() > 1
                && !lines.lines.iter().any(|line| line.page_break_after)
                && fragment.height().raw() > self.content.bottom().raw() - y.raw()
                && self.columns[next_col].width != self.column().width
                && run.fragment_for_column(next_col, idx).height() <= next_capacity
        )
    }

    fn place(&mut self, run: &SectionRun, idx: usize, allow_split: bool, may_advance_whole: bool) {
        let gidx = self.base + idx as u32;
        self.at = FlowPos::at(gidx);
        let mut fragment = run.fragment_for_column(self.col, idx).clone();

        let advance_whole = allow_split
            && may_advance_whole
            && self.would_advance_whole(run, idx, &fragment, self.y);
        if advance_whole {
            self.advance();
            fragment = run.fragment_for_column(self.col, idx).clone();
        }

        match &fragment {
            BlockFragment::Paragraph {
                id,
                lines,
                box_metrics,
                break_control,
                decor,
            } if lines.lines.iter().any(|l| l.page_break_after)
                || (lines.lines.len() > 1 && allow_split && !break_control.keep_lines) =>
            {
                self.place_paragraph(
                    run,
                    idx,
                    gidx,
                    *id,
                    lines,
                    *box_metrics,
                    *break_control,
                    *decor,
                );
            }
            BlockFragment::TableRow {
                table, can_split, ..
            } => {
                self.place_table_row(run, idx, gidx, &fragment, *table, *can_split);
            }
            _ => {
                let mut selected = fragment;
                let mut height = selected.height();
                if !self.at_column_start() && height.raw() > self.remaining() {
                    self.advance();
                    selected = run.fragment_for_column(self.col, idx).clone();
                    height = selected.height();
                }
                self.push(selected, height, self.column().width);
                self.at = FlowPos::at(gidx + 1);
            }
        }
    }

    fn push(&mut self, fragment: BlockFragment, height: Twip, width: Twip) {
        if self.placed.is_empty() {
            self.page_start = self.at;
        }
        let col = self.column();
        let rect = Rect::new(
            Point::new(col.x + self.x_shift(), self.y),
            Size::new(width, height),
        );
        self.placed.push(PlacedFragment {
            fragment,
            rect,
            section: Some(self.config.section),
        });
        self.y = self.y + height;
        self.page_max_y = Twip(self.page_max_y.raw().max(self.y.raw()));
    }

    #[allow(clippy::too_many_arguments)]
    fn place_paragraph(
        &mut self,
        run: &SectionRun,
        index: usize,
        gidx: u32,
        id: NodeId,
        lines: &LineLayout,
        box_metrics: BoxMetrics,
        break_control: BreakControl,
        decor: ParagraphDecor,
    ) {
        let mut active = lines.clone();
        let mut n = active.lines.len();
        let widow = break_control.widow_control;
        let mut start = 0;
        let mut is_head = true;
        while start < n {
            self.at = FlowPos {
                fragment: gidx,
                line: start as u32,
            };
            let space_before = if is_head {
                box_metrics.space_before.raw()
            } else {
                0
            };
            let avail = self.remaining() - space_before;

            let mut take = 0;
            let mut used = 0;
            while start + take < n {
                let h = active.lines[start + take].height.raw();
                if used + h > avail {
                    break;
                }
                used += h;
                take += 1;
            }

            if take == 0 {
                if self.at_column_start() {
                    take = 1;
                    used = active.lines[start].height.raw();
                } else {
                    self.advance();
                    continue;
                }
            }

            let forced = active.lines[start..start + take]
                .iter()
                .position(|l| l.page_break_after);
            if let Some(k) = forced {
                let new_take = k + 1;
                used -= active.lines[start + new_take..start + take]
                    .iter()
                    .map(|l| l.height.raw())
                    .sum::<i32>();
                take = new_take;
            }
            let forced_line = forced.map(|relative| &active.lines[start + relative]);
            let forced_kind = forced_line.map(|line| match line.line_break {
                crate::docs::layout::text::LineBreak::Column => {
                    crate::docs::layout::text::LineBreak::Column
                }
                _ => crate::docs::layout::text::LineBreak::Page,
            });
            let forced_offset = forced_line.map(|line| line.range.end.offset);
            let forced_occurrence = forced_line.map(|forced| {
                active.lines[..start + take]
                    .iter()
                    .filter(|line| {
                        line.page_break_after
                            && line.range.end.offset == forced.range.end.offset
                            && line.line_break == forced.line_break
                    })
                    .count()
                    .saturating_sub(1)
            });
            let forced = forced_kind.is_some();

            if !forced
                && widow
                && is_head
                && !self.at_column_start()
                && start + take < n
                && take < MIN_WIDOW_ORPHAN
                && n >= MIN_WIDOW_ORPHAN
            {
                self.advance();
                continue;
            }
            if !forced
                && widow
                && start + take < n
                && (n - start - take) < MIN_WIDOW_ORPHAN
                && take > 1
            {
                take -= 1;
                used -= active.lines[start + take].height.raw();
            }

            let is_tail = start + take == n;
            let space_after = if is_tail {
                box_metrics.space_after.raw()
            } else {
                0
            };
            let chunk = slice_paragraph(
                id,
                &active,
                box_metrics,
                break_control,
                decor,
                start..start + take,
            );
            let width = self.column().width;
            self.push(chunk, Twip(used + space_before + space_after), width);
            start += take;
            is_head = false;
            self.at = if start == n {
                FlowPos::at(gidx + 1)
            } else {
                FlowPos {
                    fragment: gidx,
                    line: start as u32,
                }
            };

            if let Some(kind) = forced_kind {
                match kind {
                    crate::docs::layout::text::LineBreak::Column => self.advance(),
                    crate::docs::layout::text::LineBreak::Page => self.new_page(),
                    _ => unreachable!("forced kind is page or column"),
                }

                if start < n
                    && let BlockFragment::Paragraph {
                        lines: alternate, ..
                    } = run.fragment_for_column(self.col, index)
                    && let Some(offset) = forced_offset
                    && let Some(position) = alternate
                        .lines
                        .iter()
                        .enumerate()
                        .filter(|(_, line)| {
                            line.page_break_after
                                && line.range.end.offset == offset
                                && match kind {
                                    crate::docs::layout::text::LineBreak::Column => {
                                        line.line_break
                                            == crate::docs::layout::text::LineBreak::Column
                                    }
                                    crate::docs::layout::text::LineBreak::Page => {
                                        line.line_break
                                            != crate::docs::layout::text::LineBreak::Column
                                    }
                                    _ => false,
                                }
                        })
                        .nth(forced_occurrence.unwrap_or(0))
                        .map(|(position, _)| position)
                {
                    active = alternate.clone();
                    n = active.lines.len();
                    start = position + 1;
                }
            } else if start < n {
                self.advance();
            }
        }
    }

    fn place_table_row(
        &mut self,
        run: &SectionRun,
        index: usize,
        gidx: u32,
        fragment: &BlockFragment,
        table: NodeId,
        can_split: bool,
    ) {
        let _ = table;
        let mut selected = fragment.clone();
        let mut height = selected.height();
        let fits = height.raw() <= self.remaining();
        if !fits && can_split && !self.remaining_too_small() {
            self.split_table_row(gidx, &selected);
            return;
        }
        if !fits && !self.at_column_start() {
            self.advance();
            selected = run.fragment_for_column(self.col, index).clone();
            height = selected.height();
        }
        self.push(selected, height, self.column().width);
        self.at = FlowPos::at(gidx + 1);
    }

    fn remaining_too_small(&self) -> bool {
        self.remaining() <= 0
    }

    fn split_table_row(&mut self, gidx: u32, fragment: &BlockFragment) {
        let BlockFragment::TableRow {
            id,
            table,
            cells,
            can_split,
            header,
            ..
        } = fragment
        else {
            return;
        };
        let is_header = *header;
        let width = self.column().width;
        let mut remaining: Vec<CellFragment> = cells.clone();
        let mut chunk = 0u32;
        loop {
            self.at = FlowPos {
                fragment: gidx,
                line: chunk,
            };
            let (head, tail, used) = split_cells(&remaining, self.remaining());
            if used == 0 {
                if self.at_column_start() {
                    let h = BlockFragment::cells_content_height(&remaining);
                    let row = make_row_chunk(*id, *table, remaining, h, *can_split, is_header);
                    self.push(row, h, width);
                    self.at = FlowPos::at(gidx + 1);
                    return;
                }
                self.advance();
                continue;
            }
            let row = make_row_chunk(*id, *table, head, Twip(used), *can_split, is_header);
            self.push(row, Twip(used), width);
            if tail.is_empty() {
                self.at = FlowPos::at(gidx + 1);
                return;
            }
            remaining = tail;
            chunk += 1;
            self.advance();
        }
    }

    fn close_band(&mut self, bottom: Twip) {
        if !self.separator || self.columns.len() < 2 || bottom.raw() <= self.band_top.raw() {
            return;
        }
        let shift = self.x_shift().raw();
        for pair in self.columns.windows(2) {
            let gap_left = pair[0].x.raw() + pair[0].width.raw();
            let gap_right = pair[1].x.raw();
            let x = Twip((gap_left + gap_right) / 2 + shift);
            self.page_separators.push(ColumnSeparator {
                x,
                top: self.band_top,
                bottom,
            });
        }
    }

    fn flush_page(&mut self) {
        self.close_band(self.page_max_y);
        if !self.placed.is_empty() {
            let flow = FlowSpan {
                start: self.page_start,
                end: self.at,
            };
            let mut page = build_page(
                self.page_index(),
                &self.config,
                self.content,
                std::mem::take(&mut self.placed),
                flow,
            );
            page.separators = std::mem::take(&mut self.page_separators);
            self.pages.push(page);
        } else {
            self.page_separators.clear();
        }
        self.reset_to_fresh_page();
    }

    fn reset_to_fresh_page(&mut self) {
        self.col = 0;
        self.content = self.current_content_area();
        self.band_top = self.content.origin.y;
        self.y = self.content.origin.y;
        self.page_max_y = self.content.origin.y;
        self.page_start = self.at;
    }

    fn current_content_area(&self) -> Rect {
        let mut content = self.config.content_area();
        if self.building_verso() {
            content.origin.x = self.config.margin_end;
        }
        let reserved = self
            .reservations
            .get(self.page_index())
            .copied()
            .unwrap_or(Twip::ZERO);
        if reserved > Twip::ZERO {
            content.size.height = Twip((content.size.height.raw() - reserved.raw()).max(0));
        }
        if let Some((page, bottom)) = self.balance_bottom
            && page == self.page_index()
        {
            content.size.height = Twip((bottom - content.origin.y).raw().max(0));
        }
        content
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::layout::block::ParagraphDecor;
    use crate::docs::layout::model::{ModelPos, ModelRange};
    use crate::docs::layout::text::{Line, LineBreak, LineLayout};
    use crate::docs::model::v1::{ColumnDef, SectionId};

    fn letter_config() -> PageConfig {
        PageConfig {
            section: SectionId::new(NodeId::from_parts(9, 1).unwrap()),
            page_size: Size::new(Twip(12_240), Twip(15_840)),
            margin_top: Twip(1_440),
            margin_bottom: Twip(1_440),
            margin_start: Twip(1_440),
            margin_end: Twip(1_440),
            header_distance: Twip(720),
            footer_distance: Twip(720),
            header_height: Twip::ZERO,
            footer_height: Twip::ZERO,
        }
    }

    fn paragraph(id: u64, height: Twip) -> BlockFragment {
        let node = NodeId::from_parts(id, 1).unwrap();
        let line = Line {
            runs: Vec::new(),
            ascent: height,
            descent: Twip::ZERO,
            height,
            clip: false,
            range: ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0)),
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
            decor: ParagraphDecor::default(),
        }
    }

    fn paragraph_with_forced_break(
        id: u64,
        first_height: Twip,
        tail_height: Twip,
        break_kind: LineBreak,
    ) -> BlockFragment {
        let node = NodeId::from_parts(id, 1).unwrap();
        let line = |start, end, height, line_break, page_break_after| Line {
            runs: Vec::new(),
            ascent: height,
            descent: Twip::ZERO,
            height,
            clip: false,
            range: ModelRange::new(ModelPos::new(node, start), ModelPos::new(node, end)),
            line_break,
            page_break_after,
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
            lines: LineLayout {
                lines: vec![
                    line(0, 5, first_height, break_kind, true),
                    line(5, 10, tail_height, LineBreak::ParagraphEnd, false),
                ],
            },
            box_metrics: BoxMetrics::default(),
            break_control: BreakControl::default(),
            decor: ParagraphDecor::default(),
        }
    }

    fn unequal_columns(config: PageConfig) -> ColumnLayout {
        column_layout(
            &SectionColumns {
                count: 2,
                space_twips: None,
                separator: None,
                equal_width: Some(false),
                columns: vec![
                    ColumnDef {
                        width_twips: 3_163,
                        space_twips: Some(40),
                    },
                    ColumnDef {
                        width_twips: 6_447,
                        space_twips: None,
                    },
                ],
            },
            config.content_area(),
        )
    }

    fn two_column_run(config: PageConfig, galley: Vec<BlockFragment>) -> SectionRun {
        let cols = SectionColumns {
            count: 2,
            space_twips: Some(720),
            separator: None,
            equal_width: None,
            columns: Vec::new(),
        };
        SectionRun {
            config,
            layout: column_layout(&cols, config.content_area()),
            galley,
            column_galleys: Vec::new(),
            starts_new_page: true,
            start_parity: None,
            mirror_margins: false,
        }
    }

    #[test]
    fn a_nonfinal_column_section_balances_before_a_continuous_section() {
        let config = letter_config();
        let run = two_column_run(
            config,
            (1..=4).map(|id| paragraph(id, Twip(2000))).collect(),
        );
        let mut following = parity_run(config, 10, None, false);
        following.starts_new_page = false;
        let result = paginate_columns(&[run.clone(), following]);
        assert_eq!(result.pages.len(), 1);
        let placed = &result.pages[0].placed;
        assert_eq!(placed.len(), 5, "no body fragment is lost while balancing");
        assert_eq!(placed[2].rect.origin.y, config.content_area().origin.y);
        assert!(placed[2].rect.origin.x > placed[0].rect.origin.x);
        assert_eq!(
            placed[4].rect.origin.y,
            config.content_area().origin.y + Twip(4000)
        );
        let final_only = paginate_columns(&[run]);
        assert_eq!(
            final_only.pages[0].placed[2].rect.origin.x, placed[0].rect.origin.x,
            "the final document section keeps sequential filling"
        );
    }

    #[test]
    fn an_explicit_column_break_retains_the_authors_column_distribution() {
        let config = letter_config();
        let mut galley: Vec<_> = (1..=4).map(|id| paragraph(id, Twip(2000))).collect();
        let BlockFragment::Paragraph { lines, .. } = &mut galley[0] else {
            unreachable!()
        };
        lines.lines[0].page_break_after = true;
        lines.lines[0].line_break = crate::docs::layout::text::LineBreak::Column;
        let mut following = parity_run(config, 10, None, false);
        following.starts_new_page = false;
        let result = paginate_columns(&[two_column_run(config, galley), following]);
        assert_eq!(result.pages.len(), 1);
        assert_eq!(
            result.pages[0].placed[4].rect.origin.y,
            config.content_area().origin.y + Twip(6000)
        );
    }

    #[test]
    fn column_balancing_search_is_bounded_independent_of_fragment_count() {
        let config = letter_config();
        let trials = |count: u64| {
            let mut paginator = ColPaginator::new(&[]);
            paginator.run_balanced_section(&two_column_run(
                config,
                (1..=count).map(|id| paragraph(id, Twip(20))).collect(),
            ));
            assert_eq!(paginator.placed.len(), count as usize);
            assert!(paginator.balance_trials <= 31);
            paginator.balance_trials
        };
        let small = trials(100);
        let large = trials(200);
        assert!(small > 0 && large > 0);
        assert!(
            large <= small + 1,
            "doubling content adds at most one height-search bit"
        );
    }

    #[test]
    fn two_column_section_fills_both_columns_on_one_page() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let row_h = 240;
        let rows = (content_h + content_h / 2) / row_h;
        let galley: Vec<_> = (0..rows)
            .map(|i| paragraph(i as u64 + 1, Twip(row_h)))
            .collect();
        let layout = paginate_columns(&[two_column_run(config, galley)]);

        assert_eq!(layout.pages.len(), 1, "1.5 columns of content fit one page");
        let xs: std::collections::BTreeSet<i32> = layout.pages[0]
            .placed
            .iter()
            .map(|p| p.rect.origin.x.raw())
            .collect();
        assert_eq!(
            xs.len(),
            2,
            "content occupies two distinct column x-positions"
        );

        let col0_x = *xs.iter().next().unwrap();
        let col0_bottom = layout.pages[0]
            .placed
            .iter()
            .filter(|p| p.rect.origin.x.raw() == col0_x)
            .map(|p| p.rect.bottom().raw())
            .max()
            .unwrap();
        assert!(
            col0_bottom > content_h - row_h,
            "column 0 is filled to the page bottom before column 1 starts"
        );
    }

    #[test]
    fn column_width_is_half_the_content_minus_the_gap() {
        let config = letter_config();
        let cols = SectionColumns {
            count: 2,
            space_twips: Some(720),
            separator: None,
            equal_width: None,
            columns: Vec::new(),
        };
        let layout = column_layout(&cols, config.content_area());
        let content_w = config.content_area().size.width.raw();
        assert_eq!(layout.columns.len(), 2);
        assert_eq!(layout.columns[0].width.raw(), (content_w - 720) / 2);
        assert!(layout.columns[1].x.raw() > layout.columns[0].x.raw());
    }

    #[test]
    fn a_continuous_section_shares_the_page_below_the_previous() {
        let config = letter_config();
        let first = SectionRun {
            config,
            layout: ColumnLayout::single(config.content_area()),
            galley: vec![paragraph(1, Twip(1_000))],
            column_galleys: Vec::new(),
            starts_new_page: true,
            start_parity: None,
            mirror_margins: false,
        };
        let second = SectionRun {
            config,
            layout: ColumnLayout::single(config.content_area()),
            galley: vec![paragraph(2, Twip(1_000))],
            column_galleys: Vec::new(),
            starts_new_page: false,
            start_parity: None,
            mirror_margins: false,
        };
        let layout = paginate_columns(&[first, second]);
        assert_eq!(
            layout.pages.len(),
            1,
            "a continuous section shares the page"
        );
        assert_eq!(layout.pages[0].placed.len(), 2);
        let top = config.content_area().origin.y.raw();
        assert_eq!(layout.pages[0].placed[0].rect.origin.y.raw(), top);
        assert_eq!(
            layout.pages[0].placed[1].rect.origin.y.raw(),
            top + 1_000,
            "the continuous section begins just below the previous section"
        );
    }

    #[test]
    fn unequal_columns_use_the_specified_per_column_widths_and_gaps() {
        let config = letter_config();
        let cols = SectionColumns {
            count: 2,
            space_twips: None,
            separator: Some(true),
            equal_width: Some(false),
            columns: vec![
                ColumnDef {
                    width_twips: 3_163,
                    space_twips: Some(40),
                },
                ColumnDef {
                    width_twips: 6_447,
                    space_twips: None,
                },
            ],
        };
        let content = config.content_area();
        let layout = column_layout(&cols, content);
        assert_eq!(layout.columns.len(), 2);
        assert_eq!(layout.columns[0].x.raw(), content.origin.x.raw());
        assert_eq!(layout.columns[0].width.raw(), 3_163);
        assert_eq!(
            layout.columns[1].x.raw(),
            content.origin.x.raw() + 3_163 + 40,
            "the second column follows the first plus its own 40-twip gap"
        );
        assert_eq!(layout.columns[1].width.raw(), 6_447);
        assert_eq!(layout.flow_width().raw(), 6_447);
    }

    #[test]
    fn forced_column_break_resumes_from_the_matching_wide_galley_offset() {
        let config = letter_config();
        let layout = unequal_columns(config);
        let canonical = paragraph_with_forced_break(1, Twip(640), Twip(740), LineBreak::Column);
        let narrow = paragraph_with_forced_break(1, Twip(310), Twip(410), LineBreak::Column);
        let wide = paragraph_with_forced_break(1, Twip(320), Twip(220), LineBreak::Column);
        let pages = paginate_columns(&[SectionRun {
            config,
            layout,
            galley: vec![canonical],
            column_galleys: vec![vec![narrow], vec![wide]],
            starts_new_page: true,
            start_parity: None,
            mirror_margins: false,
        }])
        .pages;

        assert_eq!(pages.len(), 1, "a column break remains on the same page");
        assert_eq!(pages[0].placed.len(), 2);
        let head = &pages[0].placed[0];
        let tail = &pages[0].placed[1];
        assert_eq!(head.rect.size.width, Twip(3_163));
        assert_eq!(head.rect.size.height, Twip(310));
        assert_eq!(tail.rect.size.width, Twip(6_447));
        assert_eq!(
            tail.rect.size.height,
            Twip(220),
            "the tail comes from the wide galley at the matching model offset"
        );
        assert!(tail.rect.origin.x > head.rect.origin.x);
    }

    #[test]
    fn forced_page_break_starts_a_new_page_instead_of_the_next_column() {
        let config = letter_config();
        let run = two_column_run(
            config,
            vec![paragraph_with_forced_break(
                1,
                Twip(300),
                Twip(200),
                LineBreak::Page,
            )],
        );
        let pages = paginate_columns(&[run]).pages;

        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].placed.len(), 1);
        assert_eq!(pages[1].placed.len(), 1);
        assert_eq!(
            pages[0].placed[0].rect.origin.x, pages[1].placed[0].rect.origin.x,
            "a page break restarts in the first physical column"
        );
    }

    #[test]
    fn equal_width_true_ignores_explicit_column_widths() {
        let config = letter_config();
        let cols = SectionColumns {
            count: 2,
            space_twips: Some(720),
            separator: None,
            equal_width: Some(true),
            columns: vec![
                ColumnDef {
                    width_twips: 3_163,
                    space_twips: Some(40),
                },
                ColumnDef {
                    width_twips: 6_447,
                    space_twips: None,
                },
            ],
        };
        let content_w = config.content_area().size.width.raw();
        let layout = column_layout(&cols, config.content_area());
        assert_eq!(layout.columns[0].width.raw(), (content_w - 720) / 2);
        assert_eq!(layout.columns[1].width.raw(), (content_w - 720) / 2);
    }

    #[test]
    fn separator_rule_is_emitted_between_columns_when_sep_is_set() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let cols = SectionColumns {
            count: 2,
            space_twips: Some(720),
            separator: Some(true),
            equal_width: None,
            columns: Vec::new(),
        };
        let row_h = 240;
        let rows = content_h / row_h + 4;
        let galley: Vec<_> = (0..rows)
            .map(|i| paragraph(i as u64 + 1, Twip(row_h)))
            .collect();
        let run = SectionRun {
            config,
            layout: column_layout(&cols, config.content_area()),
            galley,
            column_galleys: Vec::new(),
            starts_new_page: true,
            start_parity: None,
            mirror_margins: false,
        };
        let layout = paginate_columns(&[run]);
        assert_eq!(layout.pages.len(), 1);
        let seps = &layout.pages[0].separators;
        assert_eq!(seps.len(), 1, "one rule between the two columns");
        let content = config.content_area();
        let col_w = (content.size.width.raw() - 720) / 2;
        let expected_x = content.origin.x.raw() + col_w + 720 / 2;
        assert_eq!(seps[0].x.raw(), expected_x);
        assert_eq!(seps[0].top.raw(), content.origin.y.raw());
        assert!(
            seps[0].bottom.raw() > seps[0].top.raw(),
            "the rule spans a positive band height"
        );
    }

    #[test]
    fn no_separator_rule_when_sep_is_absent() {
        let config = letter_config();
        let galley = vec![paragraph(1, Twip(400)), paragraph(2, Twip(400))];
        let layout = paginate_columns(&[two_column_run(config, galley)]);
        assert!(
            layout.pages.iter().all(|p| p.separators.is_empty()),
            "no separator rules without w:cols/@w:sep"
        );
    }

    fn parity_run(
        config: PageConfig,
        id: u64,
        start_parity: Option<PageParity>,
        mirror_margins: bool,
    ) -> SectionRun {
        SectionRun {
            config,
            layout: ColumnLayout::single(config.content_area()),
            galley: vec![paragraph(id, Twip(400))],
            column_galleys: Vec::new(),
            starts_new_page: true,
            start_parity,
            mirror_margins,
        }
    }

    #[test]
    fn a_parity_section_at_the_document_start_gets_no_leading_blank_page() {
        let config = letter_config();
        let layout = paginate_columns(&[parity_run(config, 1, Some(PageParity::Even), false)]);
        assert_eq!(layout.pages.len(), 1);
        assert_eq!(layout.pages[0].placed.len(), 1);
    }

    #[test]
    fn a_parity_blank_page_stays_with_the_preceding_section() {
        let first = letter_config();
        let mut second = letter_config();
        second.section = SectionId::new(NodeId::from_parts(77, 1).unwrap());
        let layout = paginate_columns(&[
            parity_run(first, 1, None, false),
            parity_run(second, 2, Some(PageParity::Odd), false),
        ]);

        assert_eq!(layout.pages.len(), 3, "the parity blank page is missing");
        let blank = &layout.pages[1];
        assert!(blank.placed.is_empty());
        assert_eq!(
            blank.section, first.section,
            "the blank page belongs to the section it follows, so that section's \
             header/footer is painted on it"
        );
        assert_eq!(blank.number, 2);
        assert_eq!(blank.start, blank.end);
        assert_eq!(blank.start, layout.pages[0].end);
        assert_eq!(layout.pages[2].section, second.section);
    }

    #[test]
    fn section_start_parity_maps_only_the_two_parity_break_types() {
        let mut section = SectionBoundary {
            id: SectionId::new(NodeId::from_parts(5, 1).unwrap()),
            page_size: crate::docs::model::v1::PageSize {
                width_twips: 12_240,
                height_twips: 15_840,
            },
            page_margins: crate::docs::model::v1::PageMargins {
                top_twips: 1_440,
                bottom_twips: 1_440,
                start_twips: 1_440,
                end_twips: 1_440,
                header_twips: None,
                footer_twips: None,
                gutter_twips: None,
            },
            columns: SectionColumns {
                count: 1,
                space_twips: None,
                separator: None,
                equal_width: None,
                columns: Vec::new(),
            },
            headers: Vec::new(),
            footers: Vec::new(),
            section_type: None,
            title_page: None,
            vertical_alignment: None,
            page_numbering: Default::default(),
            doc_grid: Default::default(),
            orientation: None,
            paper_source: Default::default(),
            page_borders: Default::default(),
            line_numbering: Default::default(),
            watermark: None,
            footnote_props: Default::default(),
            endnote_props: Default::default(),
            text_direction: None,
            bidi: false,
            section_change: None,
        };
        use crate::docs::model::v1::SectionType;
        for (start_type, expected) in [
            (None, None),
            (Some(SectionType::NextPage), None),
            (Some(SectionType::Continuous), None),
            (Some(SectionType::NextColumn), None),
            (Some(SectionType::EvenPage), Some(PageParity::Even)),
            (Some(SectionType::OddPage), Some(PageParity::Odd)),
        ] {
            section.section_type = start_type;
            assert_eq!(section_start_parity(&section), expected, "{start_type:?}");
        }
    }

    #[test]
    fn mirrored_margins_move_the_band_to_the_outside_edge_on_verso_pages() {
        let mut config = letter_config();
        config.margin_end = Twip(2_880);
        let tall = config.content_area().size.height.raw();
        let galley = vec![
            paragraph(1, Twip(tall)),
            paragraph(2, Twip(400)),
            paragraph(3, Twip(400)),
        ];
        let run = SectionRun {
            config,
            layout: ColumnLayout::single(config.content_area()),
            galley,
            column_galleys: Vec::new(),
            starts_new_page: true,
            start_parity: None,
            mirror_margins: true,
        };
        let layout = paginate_columns(&[run]);
        assert_eq!(layout.pages.len(), 2);
        assert_eq!(layout.pages[0].content_area.origin.x, config.margin_start);
        assert_eq!(layout.pages[0].placed[0].rect.origin.x, config.margin_start);
        assert_eq!(
            layout.pages[1].content_area.origin.x, config.margin_end,
            "the verso band starts at the outside margin"
        );
        assert_eq!(
            layout.pages[1].placed[0].rect.origin.x, config.margin_end,
            "placed content moves with the band"
        );
        assert_eq!(
            layout.pages[1].content_area.size.width,
            layout.pages[0].content_area.size.width
        );
    }

    #[test]
    fn mirrored_margins_move_the_column_separator_rules_too() {
        let mut config = letter_config();
        config.margin_end = Twip(2_880);
        let content = config.content_area();
        let cols = SectionColumns {
            count: 2,
            space_twips: Some(720),
            separator: Some(true),
            equal_width: None,
            columns: Vec::new(),
        };
        let tall = content.size.height.raw();
        let run = SectionRun {
            config,
            layout: column_layout(&cols, content),
            galley: vec![
                paragraph(1, Twip(tall)),
                paragraph(2, Twip(tall)),
                paragraph(3, Twip(400)),
            ],
            column_galleys: Vec::new(),
            starts_new_page: true,
            start_parity: None,
            mirror_margins: true,
        };
        let layout = paginate_columns(&[run]);
        assert_eq!(layout.pages.len(), 2);
        let shift = config.margin_end.raw() - config.margin_start.raw();
        assert_eq!(
            layout.pages[1].separators[0].x.raw(),
            layout.pages[0].separators[0].x.raw() + shift,
            "the inter-column rule mirrors with the columns it divides"
        );
    }
}
