use std::collections::HashMap;

use crate::docs::model::NodeId;
use crate::docs::model::v1::NumberFormat;
use crate::docs::model::v1::{SectionBoundary, SectionId};

use crate::docs::layout::block::{
    BlockFragment, BoxMetrics, BreakControl, CellFragment, ParagraphDecor,
};
use crate::docs::layout::flow::shape_field_run;
use crate::docs::layout::measure::FragmentMeasure;
use crate::docs::layout::measure::MeasureLayout;
use crate::docs::layout::measure::Paginable;
use crate::docs::layout::measure::PaginableCell;
use crate::docs::layout::measure::cells_content_height;
use crate::docs::layout::model::ModelPos;
use crate::docs::layout::page::{
    AnchorContent, FlowPos, FlowSpan, Page, PaginatedLayout, PlacedFragment,
};
use crate::docs::layout::text::{FieldKind, GlyphRun, Line, LineLayout, LineShaper};
use crate::docs::layout::units::{Point, Rect, Size, Twip};

#[derive(Clone, Copy, Debug)]
pub struct PageConfig {
    pub section: SectionId,
    pub page_size: Size,
    pub margin_top: Twip,
    pub margin_bottom: Twip,
    pub margin_start: Twip,
    pub margin_end: Twip,
    pub header_distance: Twip,
    pub footer_distance: Twip,
    pub header_height: Twip,
    pub footer_height: Twip,
}

impl PageConfig {
    #[must_use]
    fn body_top(&self) -> Twip {
        if self.header_height.is_zero() {
            return self.margin_top;
        }
        self.margin_top
            .max(self.header_distance + self.header_height)
    }

    #[must_use]
    fn body_bottom(&self) -> Twip {
        if self.footer_height.is_zero() {
            return self.margin_bottom;
        }
        self.margin_bottom
            .max(self.footer_distance + self.footer_height)
    }

    #[must_use]
    pub fn content_area(&self) -> Rect {
        let width = self.page_size.width - self.margin_start - self.margin_end;
        let body_top = self.body_top();
        let height = self.page_size.height - body_top - self.body_bottom();
        Rect::new(
            Point::new(self.margin_start, body_top),
            Size::new(width.max(Twip::ZERO), height.max(Twip::ZERO)),
        )
    }

    #[must_use]
    pub fn header_band(&self) -> Rect {
        let width = self.page_size.width - self.margin_start - self.margin_end;
        Rect::new(
            Point::new(self.margin_start, self.header_distance),
            Size::new(width.max(Twip::ZERO), self.header_height),
        )
    }

    #[must_use]
    pub fn footer_band(&self) -> Rect {
        let width = self.page_size.width - self.margin_start - self.margin_end;
        let y = self.page_size.height - self.footer_distance - self.footer_height;
        Rect::new(
            Point::new(self.margin_start, y),
            Size::new(width.max(Twip::ZERO), self.footer_height),
        )
    }
}

fn reservation_for_page(reservations: &[Twip], page_index: usize) -> Twip {
    reservations.get(page_index).copied().unwrap_or(Twip::ZERO)
}

fn content_area_with_reservation(config: &PageConfig, reservation: Twip) -> Rect {
    let mut content = config.content_area();
    content.size.height = (content.size.height - reservation).max(Twip::ZERO);
    content
}

const MIN_WIDOW_ORPHAN: usize = 2;

fn keep_head_height<F: Paginable>(fragment: &F) -> i32 {
    let control = fragment.break_control();
    let n = fragment.line_count();
    let min = if control.widow_control {
        MIN_WIDOW_ORPHAN
    } else {
        1
    };
    if fragment.row_info().is_some() || control.keep_lines || n < 2 * min {
        return fragment.height().raw();
    }
    (0..min)
        .map(|line| fragment.line_height(line).raw())
        .sum::<i32>()
        .saturating_add(fragment.space_before().raw())
}

pub(crate) fn keep_group_height<F: Paginable>(group: &[F]) -> i32 {
    match group.split_last() {
        Some((last, chain)) if !chain.is_empty() => chain
            .iter()
            .map(|f| f.height().raw())
            .sum::<i32>()
            .saturating_add(keep_head_height(last)),
        _ => group.iter().map(|f| f.height().raw()).sum(),
    }
}

#[must_use]
pub fn paginate(fragments: &[BlockFragment], config: &PageConfig) -> PaginatedLayout {
    paginate_with_checkpoints(fragments, config, 0).0
}

#[must_use]
pub fn paginate_with_checkpoints(
    fragments: &[BlockFragment],
    config: &PageConfig,
    checkpoint_interval: usize,
) -> (PaginatedLayout, Vec<Checkpoint>) {
    let mut p = Paginator::new(config, fragments, Vec::new(), 0, FlowPos::at(0), None, &[]);
    p.checkpoint_interval = checkpoint_interval;
    p.run(0);
    p.flush();
    (PaginatedLayout { pages: p.pages }, p.checkpoints)
}

#[must_use]
pub fn paginate_measures(
    measures: &[FragmentMeasure],
    config: &PageConfig,
    checkpoint_interval: usize,
) -> MeasureLayout {
    let mut p = Paginator::new(config, measures, Vec::new(), 0, FlowPos::at(0), None, &[]);
    p.checkpoint_interval = checkpoint_interval;
    p.run(0);
    p.flush();
    MeasureLayout {
        pages: p.pages,
        checkpoints: p.checkpoints,
    }
}

#[must_use]
pub fn paginate_measures_from(
    measures: &[FragmentMeasure],
    base: u32,
    config: &PageConfig,
    checkpoint_interval: usize,
    checkpoint: &Checkpoint,
) -> MeasureLayout {
    assert!(
        checkpoint.at.fragment >= base && checkpoint.table_headers.iter().all(|i| *i >= base),
        "a resumed measure pagination must contain everything its checkpoint names \
         (base {base}, checkpoint at {:?}, headers {:?})",
        checkpoint.at,
        checkpoint.table_headers,
    );
    let local = Checkpoint {
        page_index: checkpoint.page_index,
        at: FlowPos {
            fragment: checkpoint.at.fragment - base,
            line: checkpoint.at.line,
        },
        current_table: checkpoint.current_table,
        table_headers: checkpoint.table_headers.iter().map(|i| i - base).collect(),
    };
    let mut p = Paginator::new(
        config,
        measures,
        Vec::new(),
        local.page_index as usize,
        local.at,
        None,
        &[],
    );
    p.checkpoint_interval = checkpoint_interval;
    p.seed_table_context(&local);
    p.run(local.at.fragment as usize);
    p.flush();
    for page in &mut p.pages {
        page.flow.start.fragment += base;
        page.flow.end.fragment += base;
    }
    for recorded in &mut p.checkpoints {
        recorded.at.fragment += base;
        for header in &mut recorded.table_headers {
            *header += base;
        }
    }
    MeasureLayout {
        pages: p.pages,
        checkpoints: p.checkpoints,
    }
}

#[must_use]
pub fn paginate_from(
    fragments: &[BlockFragment],
    config: &PageConfig,
    checkpoint: &Checkpoint,
) -> PaginatedLayout {
    let mut p = Paginator::new(
        config,
        fragments,
        Vec::new(),
        checkpoint.page_index as usize,
        checkpoint.at,
        None,
        &[],
    );
    p.seed_table_context(checkpoint);
    p.run(checkpoint.at.fragment as usize);
    p.flush();
    PaginatedLayout { pages: p.pages }
}

#[must_use]
pub fn paginate_from_based(
    fragments: &[BlockFragment],
    base: u32,
    config: &PageConfig,
    checkpoint: &Checkpoint,
) -> PaginatedLayout {
    assert!(
        checkpoint.at.fragment >= base && checkpoint.table_headers.iter().all(|i| *i >= base),
        "a windowed pagination must contain everything its checkpoint names \
         (base {base}, checkpoint at {:?}, headers {:?})",
        checkpoint.at,
        checkpoint.table_headers,
    );
    let local = Checkpoint {
        page_index: checkpoint.page_index,
        at: FlowPos {
            fragment: checkpoint.at.fragment - base,
            line: checkpoint.at.line,
        },
        current_table: checkpoint.current_table,
        table_headers: checkpoint.table_headers.iter().map(|i| i - base).collect(),
    };
    let mut layout = paginate_from(fragments, config, &local);
    for page in &mut layout.pages {
        page.flow.start.fragment += base;
        page.flow.end.fragment += base;
    }
    layout
}

#[must_use]
pub fn repaginate(
    prev: &PaginatedLayout,
    prev_galley: &[BlockFragment],
    new_galley: &[BlockFragment],
    config: &PageConfig,
) -> PaginatedLayout {
    repaginate_with_stats(prev, prev_galley, new_galley, config).0
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RepaginateStats {
    pub reused_prefix: usize,
    pub reflowed: usize,
    pub reused_tail: usize,
}

#[must_use]
pub fn repaginate_with_stats(
    prev: &PaginatedLayout,
    prev_galley: &[BlockFragment],
    new_galley: &[BlockFragment],
    config: &PageConfig,
) -> (PaginatedLayout, RepaginateStats) {
    let first_dirty = new_galley
        .iter()
        .zip(prev_galley.iter())
        .position(|(a, b)| a != b)
        .unwrap_or(new_galley.len().min(prev_galley.len()));
    repaginate_at(
        prev.clone(),
        prev_galley.len(),
        new_galley,
        first_dirty,
        common_suffix_len(prev_galley, new_galley),
        config,
    )
}

#[must_use]
pub fn repaginate_at(
    prev: PaginatedLayout,
    prev_galley_len: usize,
    new_galley: &[BlockFragment],
    first_dirty: usize,
    common_suffix: u32,
    config: &PageConfig,
) -> (PaginatedLayout, RepaginateStats) {
    let Some(resume_page) = safe_resume_page(&prev, new_galley, first_dirty, config) else {
        let layout = paginate(new_galley, config);
        let reflowed = layout.pages.len();
        return (
            layout,
            RepaginateStats {
                reused_prefix: 0,
                reflowed,
                reused_tail: 0,
            },
        );
    };
    let resume_index = prev.pages[resume_page].flow.start.fragment as usize;

    let halt = HaltLookup::build(
        &prev,
        prev_galley_len as u32,
        new_galley.len() as u32,
        common_suffix,
        resume_page,
    );

    let prev_page_count = prev.pages.len();
    let mut prefix = prev.pages;
    let tail = prefix.split_off(resume_page);
    let mut p = Paginator::new(
        config,
        new_galley,
        prefix,
        0,
        FlowPos::at(resume_index as u32),
        halt,
        &[],
    );
    p.run(resume_index);
    p.flush();

    let reflowed = p.pages.len() - resume_page;

    let mut reused_tail = 0;
    if let Some(from) = p.halted {
        let delta = new_galley.len() as i64 - prev_galley_len as i64;
        for mut page in tail.into_iter().skip(from.saturating_sub(resume_page)) {
            page.number = p.pages.len() as u32 + 1;
            page.flow.start.fragment = (i64::from(page.flow.start.fragment) + delta) as u32;
            page.flow.end.fragment = (i64::from(page.flow.end.fragment) + delta) as u32;
            p.pages.push(page);
        }
        reused_tail = prev_page_count - from;
    }
    let stats = RepaginateStats {
        reused_prefix: resume_page,
        reflowed,
        reused_tail,
    };
    (PaginatedLayout { pages: p.pages }, stats)
}

fn safe_resume_page(
    prev: &PaginatedLayout,
    prev_galley: &[BlockFragment],
    first_dirty: usize,
    config: &PageConfig,
) -> Option<usize> {
    let pages = &prev.pages;
    let first = pages.first()?;
    if first.page_size != config.page_size
        || first.content_area != config.content_area()
        || first.section != config.section
    {
        return None;
    }

    let mut dirty = first_dirty;
    while dirty > 0 && prev_galley[dirty - 1].break_control().keep_next {
        dirty -= 1;
    }

    let dirty = dirty as u32;
    let mut resume = pages.partition_point(|p| p.flow.end.fragment < dirty);
    resume = resume.min(pages.len() - 1);

    while resume > 0 && !is_clean_boundary(pages[resume].flow.start, prev_galley) {
        resume -= 1;
    }
    Some(resume)
}

fn is_clean_boundary(pos: FlowPos, galley: &[BlockFragment]) -> bool {
    let f = pos.fragment as usize;
    pos.line == 0 && (f == 0 || f > galley.len() || !galley[f - 1].break_control().keep_next)
}

fn common_suffix_len(prev: &[BlockFragment], new: &[BlockFragment]) -> u32 {
    let mut n = 0u32;
    let (mut i, mut j) = (prev.len(), new.len());
    while i > 0 && j > 0 && prev[i - 1] == new[j - 1] {
        i -= 1;
        j -= 1;
        n += 1;
    }
    n
}

struct HaltLookup {
    new_len: u32,
    suffix: u32,
    starts: HashMap<(u32, u32), usize>,
}

impl HaltLookup {
    fn build(
        prev: &PaginatedLayout,
        prev_len: u32,
        new_len: u32,
        suffix: u32,
        resume: usize,
    ) -> Option<Self> {
        if suffix == 0 {
            return None;
        }
        let mut starts = HashMap::new();
        for (idx, page) in prev.pages.iter().enumerate().skip(resume) {
            let ife = prev_len - page.flow.start.fragment;
            if (1..=suffix).contains(&ife) {
                starts.insert((ife, page.flow.start.line), idx);
            }
        }
        Some(Self {
            new_len,
            suffix,
            starts,
        })
    }

    fn match_at(&self, at: FlowPos) -> Option<usize> {
        let ife = self.new_len.checked_sub(at.fragment)?;
        if !(1..=self.suffix).contains(&ife) {
            return None;
        }
        self.starts.get(&(ife, at.line)).copied()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checkpoint {
    pub page_index: u32,
    pub at: FlowPos,
    pub current_table: Option<NodeId>,
    pub table_headers: Vec<u32>,
}

pub const DEFAULT_CHECKPOINT_INTERVAL: usize = 64;

struct Paginator<'a, F: Paginable> {
    config: &'a PageConfig,
    galley: &'a [F],
    reservations: &'a [Twip],
    content: Rect,
    content_bottom: i32,
    content_height: i32,
    pages: Vec<F::Page>,
    number_base: usize,
    placed: Vec<F::Placed>,
    cursor_y: Twip,
    at: FlowPos,
    page_start: FlowPos,
    halt: Option<HaltLookup>,
    halted: Option<usize>,
    current_table: Option<NodeId>,
    table_headers: Vec<F>,
    table_header_indices: Vec<u32>,
    mid_fragment: bool,
    checkpoint_interval: usize,
    checkpoints: Vec<Checkpoint>,
}

impl<'a, F: Paginable> Paginator<'a, F> {
    fn new(
        config: &'a PageConfig,
        galley: &'a [F],
        pages: Vec<F::Page>,
        number_base: usize,
        at: FlowPos,
        halt: Option<HaltLookup>,
        reservations: &'a [Twip],
    ) -> Self {
        let content = content_area_with_reservation(
            config,
            reservation_for_page(reservations, number_base + pages.len()),
        );
        Self {
            config,
            galley,
            reservations,
            content,
            content_bottom: content.bottom().raw(),
            content_height: content.size.height.raw(),
            pages,
            number_base,
            placed: Vec::new(),
            cursor_y: content.origin.y,
            at,
            page_start: at,
            halt,
            halted: None,
            current_table: None,
            table_headers: Vec::new(),
            table_header_indices: Vec::new(),
            mid_fragment: false,
            checkpoint_interval: 0,
            checkpoints: Vec::new(),
        }
    }

    fn page_index(&self) -> usize {
        self.number_base + self.pages.len()
    }

    fn seed_table_context(&mut self, checkpoint: &Checkpoint) {
        let galley = self.galley;
        self.current_table = checkpoint.current_table;
        self.table_header_indices
            .clone_from(&checkpoint.table_headers);
        self.table_headers = checkpoint
            .table_headers
            .iter()
            .filter_map(|index| galley.get(*index as usize).cloned())
            .collect();
    }

    fn reset_page_content(&mut self) {
        self.content = content_area_with_reservation(
            self.config,
            reservation_for_page(self.reservations, self.page_index()),
        );
        self.content_bottom = self.content.bottom().raw();
        self.content_height = self.content.size.height.raw();
    }

    fn run(&mut self, from: usize) {
        let fragments = self.galley;
        let mut i = from;
        while i < fragments.len() && self.halted.is_none() {
            self.at = FlowPos::at(i as u32);
            let mut j = i;
            while j < fragments.len() && fragments[j].break_control().keep_next {
                j += 1;
            }
            j = (j + 1).min(fragments.len());
            if let Some(k) = fragments[i..j]
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, f)| f.break_control().page_break_before)
                .map(|(k, _)| k)
            {
                j = i + k;
            }
            let group = &fragments[i..j];
            let is_keep_group = group.len() > 1 || group[0].break_control().keep_lines;
            let group_height = keep_group_height(group);
            let group_fits_page = group_height <= self.content_height;
            let is_vertical_merge_group = group.iter().any(Paginable::is_vertical_merge_row);

            let forced = group[0].break_control().page_break_before;
            let doesnt_fit_here = self.cursor_y.raw() + group_height > self.content_bottom;
            if !self.placed.is_empty()
                && (forced
                    || (is_keep_group && group_fits_page && doesnt_fit_here)
                    || (is_vertical_merge_group && doesnt_fit_here))
            {
                self.flush();
            }
            if self.halted.is_some() {
                break;
            }

            let allow_split = !is_vertical_merge_group && (!is_keep_group || !group_fits_page);
            let repeated_header_height = if is_vertical_merge_group && self.placed.is_empty() {
                match group.first().and_then(Paginable::row_info) {
                    Some(row) if !row.header && self.current_table == Some(row.table) => self
                        .table_headers
                        .iter()
                        .map(|header| header.height().raw())
                        .sum(),
                    _ => 0,
                }
            } else {
                0
            };
            let target_height = group_height.saturating_add(repeated_header_height);
            let force_overflow = is_vertical_merge_group && target_height > self.content_height;
            let last = group.len() - 1;
            for (offset, fragment) in group.iter().enumerate() {
                let allow_split =
                    allow_split || (offset == last && group.len() > 1 && !is_vertical_merge_group);
                self.place(i + offset, fragment, allow_split, force_overflow);
                if self.halted.is_some() {
                    return;
                }
            }
            i = j;
        }
    }

    fn flush(&mut self) {
        if !self.placed.is_empty() {
            let flow = FlowSpan {
                start: self.page_start,
                end: self.at,
            };
            let page = F::build_page(
                self.page_index(),
                self.config,
                self.content,
                std::mem::take(&mut self.placed),
                flow,
            );
            self.pages.push(page);
            self.reset_page_content();
            self.cursor_y = self.content.origin.y;
            self.page_start = self.at;
            self.record_checkpoint();
            if self.halted.is_none()
                && let Some(halt) = &self.halt
            {
                self.halted = halt.match_at(self.at);
            }
        }
    }

    fn record_checkpoint(&mut self) {
        if self.checkpoint_interval == 0 {
            return;
        }
        let pages = self.page_index();
        if pages == 0
            || !pages.is_multiple_of(self.checkpoint_interval)
            || !self.is_resumable_boundary()
        {
            return;
        }
        self.checkpoints.push(Checkpoint {
            page_index: pages as u32,
            at: self.at,
            current_table: self.current_table,
            table_headers: self.table_header_indices.clone(),
        });
    }

    fn is_resumable_boundary(&self) -> bool {
        let fragment = self.at.fragment as usize;
        !self.mid_fragment
            && self.at.line == 0
            && fragment < self.galley.len()
            && (fragment == 0 || !self.galley[fragment - 1].break_control().keep_next)
    }

    fn remaining(&self) -> i32 {
        self.content_bottom - self.cursor_y.raw()
    }

    fn push(&mut self, fragment: F, height: Twip) {
        if self.placed.is_empty() {
            self.page_start = self.at;
        }
        let rect = Rect::new(
            Point::new(self.content.origin.x, self.cursor_y),
            Size::new(self.content.size.width, height),
        );
        self.placed
            .push(fragment.into_placed(rect, self.config.section));
        self.cursor_y = self.cursor_y + height;
    }

    fn place(&mut self, idx: usize, fragment: &F, allow_split: bool, force_overflow: bool) {
        self.at = FlowPos::at(idx as u32);
        let row = fragment.row_info();
        if row.is_none() {
            self.leave_table();
        }
        match row {
            Some(row) => {
                self.place_table_row(
                    idx,
                    fragment,
                    row.table,
                    row.can_split && allow_split,
                    row.header,
                    force_overflow,
                );
            }
            None if fragment.any_line_page_break_after()
                || (fragment.line_count() > 1
                    && allow_split
                    && !fragment.break_control().keep_lines) =>
            {
                self.place_paragraph(idx, fragment);
            }
            None => {
                let height = fragment.height();
                if !self.placed.is_empty() && height.raw() > self.remaining() {
                    self.flush();
                    if self.halted.is_some() {
                        return;
                    }
                }
                self.push(fragment.clone(), height);
                self.at = FlowPos::at(idx as u32 + 1);
            }
        }
    }

    fn place_table_row(
        &mut self,
        idx: usize,
        fragment: &F,
        table: NodeId,
        can_split: bool,
        header: bool,
        force_overflow: bool,
    ) {
        self.enter_table(table);
        self.at = FlowPos::at(idx as u32);
        if force_overflow {
            self.repeat_headers_if_needed(idx, header);
            self.push(fragment.clone(), fragment.height());
            self.at = FlowPos::at(idx as u32 + 1);
            self.capture_header(idx, fragment, header);
            return;
        }
        let can_split = can_split && !header;
        let height = fragment.height();
        let fits = height.raw() <= self.remaining();

        if !fits && can_split {
            self.split_table_row(idx, fragment);
            self.capture_header(idx, fragment, header);
            return;
        }
        if !fits && !self.placed.is_empty() {
            self.flush();
            if self.halted.is_some() {
                return;
            }
        }
        self.repeat_headers_if_needed(idx, header);
        self.push(fragment.clone(), height);
        self.at = FlowPos::at(idx as u32 + 1);
        self.capture_header(idx, fragment, header);
    }

    fn split_table_row(&mut self, idx: usize, fragment: &F) {
        self.mid_fragment = true;
        self.split_row_chunks(idx, fragment);
        self.mid_fragment = false;
    }

    fn split_row_chunks(&mut self, idx: usize, fragment: &F) {
        let Some(row) = fragment.row_info() else {
            return;
        };
        let is_header = row.header;
        let mut remaining: Vec<F::Cell> = fragment.cells().to_vec();
        let mut chunk = 0u32;
        loop {
            self.at = FlowPos {
                fragment: idx as u32,
                line: chunk,
            };
            let (head, tail, used) = split_cells(&remaining, self.remaining());
            if used == 0 {
                if self.placed.is_empty() {
                    let h = cells_content_height(&remaining);
                    let row = fragment.row_chunk(remaining, h);
                    self.push(row, h);
                    self.at = FlowPos::at(idx as u32 + 1);
                    return;
                }
                self.flush();
                if self.halted.is_some() {
                    return;
                }
                self.repeat_headers_if_needed(idx, is_header);
                continue;
            }
            let row = fragment.row_chunk(head, Twip(used));
            self.push(row, Twip(used));
            if tail.is_empty() {
                self.at = FlowPos::at(idx as u32 + 1);
                return;
            }
            remaining = tail;
            chunk += 1;
            self.flush();
            if self.halted.is_some() {
                return;
            }
            self.repeat_headers_if_needed(idx, is_header);
        }
    }

    fn enter_table(&mut self, table: NodeId) {
        if self.current_table != Some(table) {
            self.current_table = Some(table);
            self.table_headers.clear();
            self.table_header_indices.clear();
        }
    }

    fn leave_table(&mut self) {
        self.current_table = None;
        self.table_headers.clear();
        self.table_header_indices.clear();
    }

    fn capture_header(&mut self, idx: usize, fragment: &F, header: bool) {
        if header {
            self.table_headers.push(fragment.clone());
            self.table_header_indices.push(idx as u32);
        }
    }

    fn repeat_headers_if_needed(&mut self, idx: usize, header: bool) {
        if header || self.table_headers.is_empty() || !self.placed.is_empty() {
            return;
        }
        let header_total: i32 = self.table_headers.iter().map(|h| h.height().raw()).sum();
        if header_total >= self.remaining() {
            return;
        }
        self.page_start = FlowPos::at(idx as u32);
        for h in self.table_headers.clone() {
            let height = h.height();
            let rect = Rect::new(
                Point::new(self.content.origin.x, self.cursor_y),
                Size::new(self.content.size.width, height),
            );
            self.placed.push(h.into_placed(rect, self.config.section));
            self.cursor_y = self.cursor_y + height;
        }
    }

    fn place_paragraph(&mut self, idx: usize, fragment: &F) {
        let n = fragment.line_count();
        let widow = fragment.break_control().widow_control;
        let mut start = 0;
        let mut is_head = true;
        while start < n && self.halted.is_none() {
            self.at = FlowPos {
                fragment: idx as u32,
                line: start as u32,
            };
            let space_before = if is_head {
                fragment.space_before().raw()
            } else {
                0
            };
            let avail = self.remaining() - space_before;

            let mut take = 0;
            let mut used = 0;
            while start + take < n {
                let h = fragment.line_height(start + take).raw();
                if used + h > avail {
                    break;
                }
                used += h;
                take += 1;
            }

            if take == 0 {
                if self.placed.is_empty() {
                    take = 1;
                    used = fragment.line_height(start).raw();
                } else {
                    self.flush();
                    continue;
                }
            }

            let forced = (0..take).find(|offset| fragment.line_page_break_after(start + offset));
            if let Some(k) = forced {
                let new_take = k + 1;
                used -= (new_take..take)
                    .map(|offset| fragment.line_height(start + offset).raw())
                    .sum::<i32>();
                take = new_take;
            }
            let forced = forced.is_some();

            if !forced
                && widow
                && is_head
                && !self.placed.is_empty()
                && start + take < n
                && take < MIN_WIDOW_ORPHAN
                && n >= MIN_WIDOW_ORPHAN
            {
                self.flush();
                continue;
            }
            if !forced
                && widow
                && start + take < n
                && (n - start - take) < MIN_WIDOW_ORPHAN
                && take > 1
            {
                take -= 1;
                used -= fragment.line_height(start + take).raw();
            }

            let is_tail = start + take == n;
            let space_after = if is_tail {
                fragment.space_after().raw()
            } else {
                0
            };
            let chunk = fragment.slice_paragraph(start..start + take);
            self.push(chunk, Twip(used + space_before + space_after));
            start += take;
            is_head = false;
            self.at = if is_tail {
                FlowPos::at(idx as u32 + 1)
            } else {
                FlowPos {
                    fragment: idx as u32,
                    line: start as u32,
                }
            };
            if start < n || forced {
                self.flush();
            }
        }
    }
}

pub(crate) fn slice_paragraph(
    id: NodeId,
    lines: &LineLayout,
    box_metrics: BoxMetrics,
    break_control: BreakControl,
    decor: ParagraphDecor,
    range: core::ops::Range<usize>,
) -> BlockFragment {
    let is_head = range.start == 0;
    let is_tail = range.end == lines.lines.len();
    let y_offset: i32 = lines.lines[..range.start]
        .iter()
        .map(|l| l.height.raw())
        .sum();
    let sliced: Vec<_> = lines.lines[range]
        .iter()
        .map(|line| {
            let mut line = line.clone();
            line.translate_contents_y(Twip(-y_offset));
            line
        })
        .collect();
    BlockFragment::Paragraph {
        id,
        lines: LineLayout { lines: sliced },
        box_metrics: BoxMetrics {
            space_before: if is_head {
                box_metrics.space_before
            } else {
                Twip::ZERO
            },
            space_after: if is_tail {
                box_metrics.space_after
            } else {
                Twip::ZERO
            },
            ..box_metrics
        },
        break_control,
        decor,
    }
}

pub(crate) fn make_row_chunk(
    id: NodeId,
    table: NodeId,
    cells: Vec<CellFragment>,
    height: Twip,
    can_split: bool,
    header: bool,
) -> BlockFragment {
    BlockFragment::TableRow {
        id,
        table,
        cells,
        height,
        can_split,
        header,
        merge_keep_next: false,
        clip: false,
    }
}

pub(crate) fn split_cells<C: PaginableCell>(cells: &[C], avail: i32) -> (Vec<C>, Vec<C>, i32) {
    let mut head = Vec::with_capacity(cells.len());
    let mut tail = Vec::with_capacity(cells.len());
    let mut used = 0;
    let mut has_tail = false;
    for cell in cells {
        let vertical_margins = cell.vertical_margins().raw();
        let content_avail = avail.saturating_sub(vertical_margins);
        let (head_blocks, tail_blocks, cell_used) = split_blocks(cell.blocks(), content_avail);
        if cell_used > 0 || !head_blocks.is_empty() {
            used = used.max(cell_used.saturating_add(vertical_margins));
        }
        head.push(cell.with_blocks(head_blocks));
        if !tail_blocks.is_empty() {
            has_tail = true;
        }
        tail.push(cell.with_blocks(tail_blocks));
    }
    if !has_tail {
        tail.clear();
    }
    (head, tail, used)
}

fn split_blocks<F: Paginable>(blocks: &[F], avail: i32) -> (Vec<F>, Vec<F>, i32) {
    let mut head = Vec::new();
    let mut tail = Vec::new();
    let mut y = 0;
    let mut splitting = true;
    for block in blocks {
        if !splitting {
            tail.push(block.clone());
            continue;
        }
        let height = block.height().raw();
        if y + height <= avail {
            head.push(block.clone());
            y += height;
            continue;
        }
        if block.line_count() > 1 && !block.break_control().keep_lines {
            let (head_frag, tail_frag, used) = split_paragraph_at(block, avail - y);
            if let Some(head_frag) = head_frag {
                head.push(head_frag);
                y += used;
            }
            if let Some(tail_frag) = tail_frag {
                tail.push(tail_frag);
            }
        } else {
            tail.push(block.clone());
        }
        splitting = false;
    }
    (head, tail, y)
}

fn split_paragraph_at<F: Paginable>(fragment: &F, avail: i32) -> (Option<F>, Option<F>, i32) {
    let n = fragment.line_count();
    let space_before = fragment.space_before().raw();
    let budget = avail - space_before;
    let mut take = 0;
    let mut used = 0;
    while take < n {
        let line_h = fragment.line_height(take).raw();
        if used + line_h > budget {
            break;
        }
        used += line_h;
        take += 1;
    }
    if take == 0 {
        return (None, Some(fragment.slice_paragraph(0..n)), 0);
    }
    let head = fragment.slice_paragraph(0..take);
    let tail = fragment.slice_paragraph(take..n);
    (Some(head), Some(tail), space_before + used)
}

pub(crate) fn build_page(
    index: usize,
    config: &PageConfig,
    content: Rect,
    placed: Vec<PlacedFragment>,
    flow: FlowSpan,
) -> Page {
    let start = ModelPos::new(placed.first().unwrap().fragment.node_id(), 0);
    let end = ModelPos::new(placed.last().unwrap().fragment.node_id(), 0);
    let mut page = page_shell(index, config, content, flow, start);
    page.placed = placed;
    page.end = end;
    page
}

pub(crate) fn build_blank_page(
    index: usize,
    config: &PageConfig,
    content: Rect,
    flow: FlowSpan,
    anchor: ModelPos,
) -> Page {
    page_shell(index, config, content, flow, anchor)
}

fn page_shell(
    index: usize,
    config: &PageConfig,
    content: Rect,
    flow: FlowSpan,
    at: ModelPos,
) -> Page {
    Page {
        number: (index + 1) as u32,
        section: config.section,
        page_size: config.page_size,
        content_area: content,
        placed: Vec::new(),
        header: Vec::new(),
        footer: Vec::new(),
        anchored: Vec::new(),
        footnotes: Vec::new(),
        separators: Vec::new(),
        page_borders: None,
        line_numbers: Vec::new(),
        watermark: None,
        start: at,
        end: at,
        flow,
    }
}

pub fn resolve_fields(layout: &mut PaginatedLayout, shaper: &dyn LineShaper) {
    let labels = decimal_page_labels(layout);
    let total = layout.pages.len().to_string();
    resolve_fields_labeled(layout, &labels, &total, shaper);
}

pub(crate) fn resolve_fields_labeled(
    layout: &mut PaginatedLayout,
    labels: &[String],
    total: &str,
    shaper: &dyn LineShaper,
) {
    resolve_fields_labeled_with_total(layout, labels, total, shaper);
}

pub(crate) fn resolve_fields_labeled_with_total(
    layout: &mut PaginatedLayout,
    labels: &[String],
    total: &str,
    shaper: &dyn LineShaper,
) {
    for (index, page) in layout.pages.iter_mut().enumerate() {
        let fallback = page.number.to_string();
        let label = labels.get(index).unwrap_or(&fallback);
        for placed in &mut page.placed {
            resolve_in_fragment(&mut placed.fragment, label, total, shaper);
        }
        for placed in &mut page.header {
            resolve_in_fragment(&mut placed.fragment, label, total, shaper);
        }
        for placed in &mut page.footer {
            resolve_in_fragment(&mut placed.fragment, label, total, shaper);
        }
    }
}

fn decimal_page_labels(layout: &PaginatedLayout) -> Vec<String> {
    layout
        .pages
        .iter()
        .map(|page| page.number.to_string())
        .collect()
}

pub fn page_number_labels(layout: &PaginatedLayout, sections: &[SectionBoundary]) -> Vec<String> {
    page_number_labels_for(layout.pages.iter().map(|page| page.section), sections)
}

#[must_use]
pub fn first_page_labels(
    layout: &PaginatedLayout,
    sections: &[SectionBoundary],
) -> HashMap<NodeId, String> {
    let labels = page_number_labels(layout, sections);
    let mut out: HashMap<NodeId, String> = HashMap::new();
    for (index, page) in layout.pages.iter().enumerate() {
        let Some(label) = labels.get(index) else {
            continue;
        };
        for placed in &page.placed {
            note_first_page_label(&placed.fragment, label, &mut out);
        }
    }
    out
}

fn note_first_page_label(fragment: &BlockFragment, label: &str, out: &mut HashMap<NodeId, String>) {
    out.entry(fragment.node_id())
        .or_insert_with(|| label.to_owned());
    if let BlockFragment::TableRow { cells, .. } = fragment {
        for cell in cells {
            for block in &cell.blocks {
                note_first_page_label(block, label, out);
            }
        }
    }
}

#[must_use]
pub(crate) fn page_number_label_at(section: Option<&SectionBoundary>, index: usize) -> String {
    let numbering = section.map(|s| &s.page_numbering);
    let start = numbering
        .and_then(|n| n.start)
        .map_or(1, |value| value.max(0) as u32);
    let fmt = numbering
        .and_then(|n| n.format.as_ref())
        .map(page_number_format_token);
    format_page_number(start.saturating_add(index as u32), fmt)
}

fn page_number_labels_for(
    page_sections: impl Iterator<Item = SectionId>,
    sections: &[SectionBoundary],
) -> Vec<String> {
    let numbering = |id: SectionId| {
        sections
            .iter()
            .find(|s| s.id == id)
            .map(|s| &s.page_numbering)
    };
    let mut labels = Vec::new();
    let mut counter: u32 = 0;
    let mut prev_section: Option<SectionId> = None;
    for section in page_sections {
        let page_numbering = numbering(section);
        let start = page_numbering.and_then(|n| n.start);
        counter = if prev_section != Some(section) {
            match start {
                Some(value) => value.max(0) as u32,
                None => counter + 1,
            }
        } else {
            counter + 1
        };
        prev_section = Some(section);
        let fmt = page_numbering
            .and_then(|n| n.format.as_ref())
            .map(page_number_format_token);
        labels.push(format_page_number(counter, fmt));
    }
    labels
}

fn page_number_format_token(format: &NumberFormat) -> &str {
    match format {
        NumberFormat::Decimal => "decimal",
        NumberFormat::Bullet => "bullet",
        NumberFormat::LowerRoman => "lowerRoman",
        NumberFormat::UpperRoman => "upperRoman",
        NumberFormat::LowerLetter => "lowerLetter",
        NumberFormat::UpperLetter => "upperLetter",
        NumberFormat::Ordinal => "ordinal",
        NumberFormat::CardinalText => "cardinalText",
        NumberFormat::OrdinalText => "ordinalText",
        NumberFormat::DecimalZero => "decimalZero",
        NumberFormat::None => "none",
        NumberFormat::Other(value) => value.as_str(),
    }
}

fn format_page_number(number: u32, fmt: Option<&str>) -> String {
    let formatted = match fmt {
        Some("lowerRoman") => to_roman(number).map(|s| s.to_lowercase()),
        Some("upperRoman") => to_roman(number),
        Some("lowerLetter") => to_letters(number),
        Some("upperLetter") => to_letters(number).map(|s| s.to_uppercase()),
        _ => None,
    };
    formatted.unwrap_or_else(|| number.to_string())
}

fn to_roman(mut number: u32) -> Option<String> {
    if number == 0 || number >= 4000 {
        return None;
    }
    const TABLE: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (value, symbol) in TABLE {
        while number >= value {
            out.push_str(symbol);
            number -= value;
        }
    }
    Some(out)
}

fn to_letters(mut number: u32) -> Option<String> {
    if number == 0 {
        return None;
    }
    let mut buf = Vec::new();
    while number > 0 {
        let rem = ((number - 1) % 26) as u8;
        buf.push(b'a' + rem);
        number = (number - 1) / 26;
    }
    buf.reverse();
    String::from_utf8(buf).ok()
}

pub fn resolve_anchored_fields(layout: &mut PaginatedLayout, shaper: &dyn LineShaper) {
    let labels = decimal_page_labels(layout);
    let total = layout.pages.len().to_string();
    resolve_anchored_fields_labeled(layout, &labels, &total, shaper);
}

pub(crate) fn resolve_anchored_fields_labeled(
    layout: &mut PaginatedLayout,
    labels: &[String],
    total: &str,
    shaper: &dyn LineShaper,
) {
    for (index, page) in layout.pages.iter_mut().enumerate() {
        let fallback = page.number.to_string();
        let label = labels.get(index).unwrap_or(&fallback);
        for anchor in &mut page.anchored {
            if let AnchorContent::TextBox { blocks, .. } = &mut anchor.content {
                for block in blocks {
                    resolve_in_fragment(block, label, total, shaper);
                }
            }
        }
    }
}

fn resolve_in_fragment(
    fragment: &mut BlockFragment,
    page_label: &str,
    total: &str,
    shaper: &dyn LineShaper,
) {
    match fragment {
        BlockFragment::Paragraph { lines, .. } => {
            for line in &mut lines.lines {
                resolve_in_line(line, page_label, total, shaper);
                for text_box in &mut line.text_boxes {
                    for block in &mut text_box.blocks {
                        resolve_in_fragment(block, page_label, total, shaper);
                    }
                }
            }
        }
        BlockFragment::TableRow { cells, .. } => {
            for cell in cells {
                for block in &mut cell.blocks {
                    resolve_in_fragment(block, page_label, total, shaper);
                }
            }
        }
    }
}

fn resolve_in_line(line: &mut Line, page_label: &str, total: &str, shaper: &dyn LineShaper) {
    if line.fields.is_empty() {
        return;
    }
    let field_runs: Vec<usize> = line.fields.iter().map(|f| f.run as usize).collect();
    for field in &mut line.fields {
        let idx = field.run as usize;
        if idx >= line.runs.len() {
            continue;
        }
        field.value = match field.kind {
            FieldKind::Page => page_label.to_string(),
            FieldKind::NumPages => total.to_owned(),
            FieldKind::Passthrough => std::mem::take(&mut field.value),
        };
        let baseline = line.runs[idx].origin.y;
        let base = line.runs[idx]
            .glyphs
            .first()
            .map_or(0, |glyph| glyph.cluster);
        let shape = shape_field_run(
            shaper,
            &field.value,
            field.style,
            Point::new(field.base_x, baseline),
            crate::docs::layout::flow::FieldAnchor::atomic(base),
        );
        line.runs[idx] = shape.run;
    }
    let Some(first) = field_runs.iter().copied().min() else {
        return;
    };
    let Some(start_x) = line
        .fields
        .iter()
        .filter(|f| f.run as usize == first)
        .map(|f| f.base_x)
        .next()
    else {
        return;
    };
    let mut pen = start_x;
    for idx in first..line.runs.len() {
        line.runs[idx].origin.x = pen;
        pen = pen + advance_of(&line.runs[idx]);
    }
    line.tab_extents.retain(|extent| extent.start < start_x);
}

fn advance_of(run: &GlyphRun) -> Twip {
    run.glyphs.iter().fold(Twip::ZERO, |a, g| a + g.advance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::layout::block::{BoxMetrics, BreakControl};
    use crate::docs::layout::model::{ModelPos, ModelRange};
    use crate::docs::layout::text::InlineTransform;
    use crate::docs::layout::text::{
        Decoration, FontId, Glyph, GlyphRun, InlineImage, InlineRule, InlineTextBox, Line,
        LineBreak, LineLayout, TextBoxContentLayout,
    };
    use crate::docs::model::NodeId;

    #[test]
    fn page_number_formats_cover_roman_and_letters_with_decimal_fallback() {
        assert_eq!(format_page_number(1, Some("lowerRoman")), "i");
        assert_eq!(format_page_number(4, Some("lowerRoman")), "iv");
        assert_eq!(format_page_number(2024, Some("upperRoman")), "MMXXIV");
        assert_eq!(format_page_number(1, Some("lowerLetter")), "a");
        assert_eq!(format_page_number(27, Some("lowerLetter")), "aa");
        assert_eq!(format_page_number(28, Some("upperLetter")), "AB");
        assert_eq!(format_page_number(5, None), "5");
        assert_eq!(format_page_number(5, Some("cardinalText")), "5");
        assert_eq!(format_page_number(4000, Some("upperRoman")), "4000");
    }

    #[test]
    fn page_number_label_at_matches_the_running_fold() {
        for (fmt, start) in [
            (None, None),
            (Some("upperRoman"), Some(7)),
            (Some("lowerLetter"), None),
            (None, Some(0)),
            (Some("lowerRoman"), Some(1)),
        ] {
            let section = numbering_section(30, fmt, start);
            let id = section.id;
            let sections = vec![section];
            let folded = page_number_labels_for(std::iter::repeat_n(id, 300), &sections);
            for (index, expected) in folded.iter().enumerate() {
                assert_eq!(
                    &page_number_label_at(sections.first(), index),
                    expected,
                    "page {index} under fmt {fmt:?} start {start:?}"
                );
            }
        }
    }

    fn numbering_section(id: u64, fmt: Option<&str>, start: Option<i32>) -> SectionBoundary {
        use crate::docs::model::v1::{
            DocGrid, NoteProperties, NumberFormat, PageBorders, PageMargins, PageNumbering,
            PageSize, PaperSource, SectionColumns,
        };
        SectionBoundary {
            id: SectionId::new(NodeId::from_parts(id, 1).unwrap()),
            page_size: PageSize {
                width_twips: 12_240,
                height_twips: 15_840,
            },
            page_margins: PageMargins {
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
            page_numbering: PageNumbering {
                format: fmt.map(|f| match f {
                    "lowerRoman" => NumberFormat::LowerRoman,
                    "upperRoman" => NumberFormat::UpperRoman,
                    "lowerLetter" => NumberFormat::LowerLetter,
                    "upperLetter" => NumberFormat::UpperLetter,
                    other => NumberFormat::Other(other.to_owned()),
                }),
                start,
            },
            doc_grid: DocGrid::default(),
            orientation: None,
            paper_source: PaperSource::default(),
            page_borders: PageBorders::default(),
            line_numbering: Default::default(),
            watermark: None,
            footnote_props: NoteProperties::default(),
            endnote_props: NoteProperties::default(),
            text_direction: None,
            bidi: false,
            section_change: None,
        }
    }

    #[test]
    fn page_labels_apply_section_format_and_start_restart() {
        let front = SectionId::new(NodeId::from_parts(10, 1).unwrap());
        let body = SectionId::new(NodeId::from_parts(11, 1).unwrap());
        let sections = [
            numbering_section(10, Some("lowerRoman"), None),
            numbering_section(11, None, Some(1)),
        ];
        let page_sections = [front, front, body, body, body];
        let labels = page_number_labels_for(page_sections.into_iter(), &sections);
        assert_eq!(labels, ["i", "ii", "1", "2", "3"]);
    }

    #[test]
    fn page_labels_continue_the_count_when_a_section_has_no_start() {
        let a = SectionId::new(NodeId::from_parts(20, 1).unwrap());
        let b = SectionId::new(NodeId::from_parts(21, 1).unwrap());
        let sections = [
            numbering_section(20, None, None),
            numbering_section(21, None, None),
        ];
        let labels = page_number_labels_for([a, a, b, b].into_iter(), &sections);
        assert_eq!(labels, ["1", "2", "3", "4"]);
    }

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
        paragraph_with(id, height, BreakControl::default())
    }

    fn paragraph_with(id: u64, height: Twip, break_control: BreakControl) -> BlockFragment {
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
            break_control,
            decor: ParagraphDecor::default(),
        }
    }

    fn multiline(
        id: u64,
        count: usize,
        line_h: Twip,
        break_control: BreakControl,
    ) -> BlockFragment {
        use crate::docs::layout::text::{FontId, Glyph, GlyphRun};
        let node = NodeId::from_parts(id, 1).unwrap();
        let lines = (0..count)
            .map(|i| {
                let baseline = Twip(line_h.raw() * (i as i32 + 1));
                Line {
                    runs: vec![GlyphRun {
                        is_marker: false,
                        is_leader: false,
                        node: None,
                        font: FontId(0),
                        size: line_h,
                        ascent: Twip(0),
                        descent: Twip(0),
                        character_scale_percent: 100,
                        color: [0, 0, 0, 255],
                        origin: Point::new(Twip::ZERO, baseline),
                        bidi_level: 0,
                        decoration: crate::docs::layout::text::Decoration::default(),
                        highlight: None,
                        shading: None,
                        glyphs: vec![Glyph {
                            id: 1,
                            advance: line_h,
                            cluster: 0,
                            is_whitespace: false,
                        }],
                    }],
                    ascent: line_h,
                    descent: Twip::ZERO,
                    clip: false,
                    height: line_h,
                    range: ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0)),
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
                }
            })
            .collect();
        BlockFragment::Paragraph {
            id: node,
            lines: LineLayout { lines },
            box_metrics: BoxMetrics::default(),
            break_control,
            decor: ParagraphDecor::default(),
        }
    }

    fn multiline_forced(id: u64, count: usize, line_h: Twip, break_after: usize) -> BlockFragment {
        let mut fragment = multiline(id, count, line_h, BreakControl::default());
        if let BlockFragment::Paragraph { lines, .. } = &mut fragment
            && let Some(line) = lines.lines.get_mut(break_after)
        {
            line.page_break_after = true;
            line.line_break = LineBreak::Hard;
        }
        fragment
    }

    #[test]
    fn paragraph_slices_rebase_every_paintable_line_child() {
        let node = tnode(900);
        let range = ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 1));
        let blank_line = |height| Line {
            runs: Vec::new(),
            ascent: height,
            descent: Twip::ZERO,
            height,
            clip: false,
            range,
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
        let mut second = blank_line(Twip(200));
        second.runs.push(GlyphRun {
            is_marker: false,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip(100),
            ascent: Twip(0),
            descent: Twip(0),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip(10), Twip(250)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: vec![Glyph {
                id: 1,
                advance: Twip(50),
                cluster: 0,
                is_whitespace: false,
            }],
        });
        second.images.push(InlineImage {
            opacity: None,
            media: "word/media/image1.png".into(),
            origin: Point::new(Twip(20), Twip(260)),
            size: Size::new(Twip(40), Twip(50)),
            crop: None,
            transform: InlineTransform::default(),
        });
        second.text_boxes.push(InlineTextBox {
            origin: Point::new(Twip(30), Twip(270)),
            size: Size::new(Twip(60), Twip(70)),
            blocks: Vec::new(),
            border: None,
            fill: None,
            content_layout: TextBoxContentLayout::default(),
        });
        second.rules.push(InlineRule {
            origin: Point::new(Twip(40), Twip(280)),
            size: Size::new(Twip(80), Twip(10)),
            color: [0, 0, 0, 255],
        });
        let lines = LineLayout {
            lines: vec![blank_line(Twip(200)), second],
        };

        let sliced = slice_paragraph(
            node,
            &lines,
            BoxMetrics::default(),
            BreakControl::default(),
            ParagraphDecor::default(),
            1..2,
        );
        let BlockFragment::Paragraph { lines, .. } = sliced else {
            unreachable!()
        };
        let line = &lines.lines[0];
        assert_eq!(line.runs[0].origin.y, Twip(50));
        assert_eq!(line.images[0].origin.y, Twip(60));
        assert_eq!(line.text_boxes[0].origin.y, Twip(70));
        assert_eq!(line.rules[0].origin.y, Twip(80));
    }

    #[test]
    fn a_forced_page_break_splits_the_paragraph_mid_paragraph() {
        let config = letter_config();
        let fragments = vec![multiline_forced(1, 4, Twip(240), 1)];
        let layout = paginate(&fragments, &config);
        assert_eq!(
            layout.page_count(),
            2,
            "the forced break starts a second page"
        );
        let head = &layout.pages[0].placed[0].fragment;
        let tail = &layout.pages[1].placed[0].fragment;
        let lines_of = |f: &BlockFragment| match f {
            BlockFragment::Paragraph { lines, .. } => lines.lines.len(),
            BlockFragment::TableRow { .. } => 0,
        };
        assert_eq!(
            lines_of(head),
            2,
            "the head holds the lines up to the break"
        );
        assert_eq!(lines_of(tail), 2, "the remainder continues on page 2");
    }

    #[test]
    fn incremental_golden_holds_with_a_forced_break_paragraph() {
        let config = letter_config();
        let prev = vec![
            multiline_forced(1, 4, Twip(240), 1),
            paragraph(2, Twip(240)),
            paragraph(3, Twip(240)),
        ];
        let new = vec![
            multiline_forced(1, 4, Twip(240), 1),
            paragraph(2, Twip(600)),
            paragraph(3, Twip(240)),
        ];
        golden(&prev, &new, &config);
    }

    #[test]
    fn short_content_fits_on_one_page() {
        let config = letter_config();
        let fragments = vec![paragraph(1, Twip(240)), paragraph(2, Twip(240))];
        let layout = paginate(&fragments, &config);
        assert_eq!(layout.page_count(), 1);
        assert_eq!(layout.pages[0].placed.len(), 2);
        assert_eq!(layout.pages[0].number, 1);
    }

    #[test]
    fn overflowing_content_breaks_to_multiple_pages() {
        let config = letter_config();
        let fragments: Vec<_> = (0..60).map(|i| paragraph(i + 1, Twip(300))).collect();
        let layout = paginate(&fragments, &config);
        assert!(
            layout.page_count() >= 2,
            "content taller than a page paginates"
        );
        let content_h = config.content_area().size.height.raw();
        for page in &layout.pages {
            let used: i32 = page.placed.iter().map(|p| p.rect.size.height.raw()).sum();
            assert!(used <= content_h, "a page never overfills its content area");
        }
        let placed: usize = layout.pages.iter().map(|p| p.placed.len()).sum();
        assert_eq!(placed, 60);
    }

    #[test]
    fn a_fragment_taller_than_the_page_is_placed_as_overflow() {
        let config = letter_config();
        let fragments = vec![paragraph(1, Twip(20_000)), paragraph(2, Twip(240))];
        let layout = paginate(&fragments, &config);
        assert_eq!(
            layout.pages[0].placed.len(),
            1,
            "the oversized block gets its own page"
        );
        assert_eq!(layout.page_count(), 2);
    }

    fn with(page_break_before: bool, keep_next: bool) -> BreakControl {
        BreakControl {
            page_break_before,
            keep_next,
            ..BreakControl::default()
        }
    }

    #[test]
    fn a_long_paragraph_splits_across_pages() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let para = multiline(1, 200, Twip(200), BreakControl::default());
        let total_lines = 200;
        let layout = paginate(&[para], &config);
        assert!(
            layout.page_count() >= 3,
            "a tall paragraph fills several pages"
        );
        let mut placed_lines = 0;
        for page in &layout.pages {
            for placed in &page.placed {
                let BlockFragment::Paragraph { lines, .. } = &placed.fragment else {
                    panic!()
                };
                placed_lines += lines.lines.len();
                let used: i32 = lines.lines.iter().map(|l| l.height.raw()).sum();
                assert!(used <= content_h, "a page never overfills");
                if let Some(first) = lines.lines.first() {
                    assert!(
                        first.runs[0].origin.y.raw() <= 200,
                        "split chunks are re-origined to the fragment top"
                    );
                }
            }
        }
        assert_eq!(placed_lines, total_lines, "no lines are lost in the split");
    }

    #[test]
    fn keep_lines_paragraph_is_not_split() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let filler = paragraph(1, Twip(content_h - 400));
        let kept = multiline(
            2,
            20,
            Twip(200),
            BreakControl {
                keep_lines: true,
                ..BreakControl::default()
            },
        );
        let layout = paginate(&[filler, kept], &config);
        assert_eq!(layout.page_count(), 2);
        assert_eq!(layout.pages[1].placed.len(), 1);
        let BlockFragment::Paragraph { lines, .. } = &layout.pages[1].placed[0].fragment else {
            panic!()
        };
        assert_eq!(
            lines.lines.len(),
            20,
            "keepLines keeps all 20 lines together"
        );
    }

    #[test]
    fn widow_control_avoids_a_lone_trailing_line() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let line_h = 200;
        let fits = (content_h / line_h) as usize - 1;
        let filler = paragraph(1, Twip(content_h - (fits as i32 + 1) * line_h));
        let para = multiline(
            2,
            fits + 2,
            Twip(line_h),
            BreakControl {
                widow_control: true,
                ..BreakControl::default()
            },
        );
        let layout = paginate(&[filler, para], &config);
        let last = layout.pages.last().unwrap();
        let BlockFragment::Paragraph { lines, .. } = &last.placed.last().unwrap().fragment else {
            panic!()
        };
        assert!(
            lines.lines.len() >= 2,
            "widow control keeps >= 2 lines on the continuation (got {})",
            lines.lines.len()
        );
    }

    #[test]
    fn page_break_before_forces_a_new_page() {
        let config = letter_config();
        let fragments = vec![
            paragraph(1, Twip(240)),
            paragraph_with(2, Twip(240), with(true, false)),
        ];
        let layout = paginate(&fragments, &config);
        assert_eq!(layout.page_count(), 2, "pageBreakBefore forces a new page");
        assert_eq!(layout.pages[0].placed.len(), 1);
        assert_eq!(layout.pages[1].placed.len(), 1);
    }

    #[test]
    fn page_break_before_wins_over_keep_next() {
        let config = letter_config();
        let fragments = vec![
            paragraph_with(1, Twip(240), with(false, true)),
            paragraph_with(2, Twip(240), with(true, false)),
        ];
        let layout = paginate(&fragments, &config);
        assert_eq!(
            layout.page_count(),
            2,
            "pageBreakBefore breaks the keep-next chain"
        );
        assert_eq!(layout.pages[0].placed.len(), 1);
        assert_eq!(layout.pages[1].placed.len(), 1);
    }

    #[test]
    fn page_break_before_on_the_first_fragment_makes_no_blank_page() {
        let config = letter_config();
        let fragments = vec![paragraph_with(1, Twip(240), with(true, false))];
        let layout = paginate(&fragments, &config);
        assert_eq!(layout.page_count(), 1, "no leading blank page");
    }

    #[test]
    fn keep_next_keeps_a_heading_with_its_body() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let mut fragments = vec![paragraph(1, Twip(content_h - 500))];
        fragments.push(paragraph_with(2, Twip(300), with(false, true)));
        fragments.push(paragraph(3, Twip(400)));
        let layout = paginate(&fragments, &config);
        assert_eq!(layout.page_count(), 2);
        let page2_nodes: Vec<_> = layout.pages[1]
            .placed
            .iter()
            .map(|p| p.fragment.node_id())
            .collect();
        assert!(
            page2_nodes.contains(&NodeId::from_parts(2, 1).unwrap())
                && page2_nodes.contains(&NodeId::from_parts(3, 1).unwrap()),
            "keepNext keeps the heading with its body on page 2"
        );
    }

    fn heading_then_long_paragraph(body_control: BreakControl) -> (PageConfig, Vec<BlockFragment>) {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let line = 240;
        let mut fragments = vec![paragraph(1, Twip(content_h - (300 + 5 * line)))];
        fragments.push(paragraph_with(2, Twip(300), with(false, true)));
        fragments.push(multiline(3, 20, Twip(line), body_control));
        (config, fragments)
    }

    fn page_nodes(layout: &PaginatedLayout, page: usize) -> Vec<NodeId> {
        layout.pages[page]
            .placed
            .iter()
            .map(|p| p.fragment.node_id())
            .collect()
    }

    #[test]
    fn keep_next_keeps_the_heading_with_the_first_lines_not_the_whole_paragraph() {
        let widow = BreakControl {
            widow_control: true,
            ..BreakControl::default()
        };
        let (config, fragments) = heading_then_long_paragraph(widow);
        let layout = paginate(&fragments, &config);
        let heading = NodeId::from_parts(2, 1).unwrap();
        let body = NodeId::from_parts(3, 1).unwrap();
        assert!(
            page_nodes(&layout, 0).contains(&heading),
            "the heading stays on page 1 with the start of its paragraph"
        );
        assert!(
            page_nodes(&layout, 0).contains(&body) && page_nodes(&layout, 1).contains(&body),
            "the paragraph after the heading splits across the page break"
        );
        let first_chunk_lines = layout.pages[0]
            .placed
            .iter()
            .find(|p| p.fragment.node_id() == body)
            .map(|p| p.fragment.line_count())
            .unwrap();
        assert_eq!(first_chunk_lines, 5, "page 1 is filled to its foot");
    }

    #[test]
    fn keep_next_moves_the_whole_group_when_the_next_paragraph_is_keep_lines() {
        let (config, fragments) = heading_then_long_paragraph(BreakControl {
            keep_lines: true,
            widow_control: true,
            ..BreakControl::default()
        });
        let layout = paginate(&fragments, &config);
        let heading = NodeId::from_parts(2, 1).unwrap();
        let body = NodeId::from_parts(3, 1).unwrap();
        assert!(!page_nodes(&layout, 0).contains(&heading));
        assert!(
            page_nodes(&layout, 1).contains(&heading) && page_nodes(&layout, 1).contains(&body)
        );
    }

    #[test]
    fn keep_next_with_too_few_lines_to_split_moves_whole() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let widow = BreakControl {
            widow_control: true,
            ..BreakControl::default()
        };
        let fragments = vec![
            paragraph(1, Twip(content_h - (300 + 2 * 240))),
            paragraph_with(2, Twip(300), with(false, true)),
            multiline(3, 3, Twip(240), widow),
        ];
        let layout = paginate(&fragments, &config);
        assert!(!page_nodes(&layout, 0).contains(&NodeId::from_parts(2, 1).unwrap()));
    }

    #[test]
    fn incremental_equals_full_when_a_keep_next_heading_splits_its_next_paragraph() {
        let config = letter_config();
        let widow = BreakControl {
            widow_control: true,
            ..BreakControl::default()
        };
        let mut prev = Vec::new();
        for i in 0..40u64 {
            if i % 4 == 0 {
                prev.push(paragraph_with(i + 1, Twip(300), with(false, true)));
            } else {
                prev.push(multiline(i + 1, 7, Twip(240), widow));
            }
        }
        let mut new = prev.clone();
        new[5] = multiline(6, 9, Twip(240), widow);
        golden(&prev, &new, &config);
        let mut new = prev.clone();
        new[20] = paragraph(21, Twip(100));
        golden(&prev, &new, &config);
    }

    fn galley(n: usize, height: Twip) -> Vec<BlockFragment> {
        (1..=n).map(|i| paragraph(i as u64, height)).collect()
    }

    fn galley_anchored(n: usize, height: Twip, every: usize) -> Vec<BlockFragment> {
        (1..=n)
            .map(|i| {
                let bc = if i > 1 && i % every == 1 {
                    with(true, false)
                } else {
                    BreakControl::default()
                };
                paragraph_with(i as u64, height, bc)
            })
            .collect()
    }

    fn golden(
        prev: &[BlockFragment],
        new: &[BlockFragment],
        config: &PageConfig,
    ) -> RepaginateStats {
        let prev_layout = paginate(prev, config);
        let (inc, stats) = repaginate_with_stats(&prev_layout, prev, new, config);
        let full = paginate(new, config);
        assert_eq!(
            inc, full,
            "incremental re-pagination must equal a full paginate"
        );
        assert_eq!(
            stats.reused_prefix + stats.reflowed + stats.reused_tail,
            full.page_count(),
            "every page is accounted for as reused-prefix, reflowed, or reused-tail"
        );
        stats
    }

    #[test]
    fn incremental_equals_full_for_an_edit_in_the_middle() {
        let config = letter_config();
        let prev = galley_anchored(300, Twip(400), 20);
        let mut new = prev.clone();
        new[150] = paragraph(151, Twip(1_200));
        let stats = golden(&prev, &new, &config);
        assert!(
            stats.reused_prefix > 0,
            "an edit mid-document reuses the pages above it: {stats:?}"
        );
        assert!(
            stats.reused_tail > 0,
            "the stabilization halt reuses the pages below it: {stats:?}"
        );
    }

    #[test]
    fn incremental_reuses_almost_everything_for_an_edit_near_the_end() {
        let config = letter_config();
        let prev = galley(300, Twip(400));
        let mut new = prev.clone();
        new[299] = paragraph(300, Twip(1_200));
        let stats = golden(&prev, &new, &config);
        assert!(
            stats.reflowed <= 2,
            "editing the last paragraph re-flows at most the final page(s): {stats:?}"
        );
        assert!(
            stats.reused_prefix > 0,
            "the pages above are reused: {stats:?}"
        );
    }

    #[test]
    fn incremental_equals_full_for_an_edit_on_the_first_page() {
        let config = letter_config();
        let prev = galley(300, Twip(400));
        let mut new = prev.clone();
        new[0] = paragraph(1, Twip(1_200));
        golden(&prev, &new, &config);
    }

    #[test]
    fn incremental_equals_full_when_a_fragment_is_inserted() {
        let config = letter_config();
        let prev = galley(300, Twip(400));
        let mut new = prev.clone();
        new.insert(150, paragraph(10_000, Twip(500)));
        golden(&prev, &new, &config);
    }

    #[test]
    fn incremental_equals_full_when_a_fragment_is_removed() {
        let config = letter_config();
        let prev = galley(300, Twip(400));
        let mut new = prev.clone();
        new.remove(150);
        golden(&prev, &new, &config);
    }

    #[test]
    fn incremental_equals_full_when_content_is_appended() {
        let config = letter_config();
        let prev = galley(300, Twip(400));
        let mut new = prev.clone();
        new.push(paragraph(10_001, Twip(400)));
        let stats = golden(&prev, &new, &config);
        assert!(
            stats.reused_prefix > 0,
            "appending reuses the whole document above"
        );
    }

    #[test]
    fn incremental_equals_full_editing_a_paragraph_that_splits_across_pages() {
        let config = letter_config();
        let mut prev = vec![paragraph(1, Twip(400))];
        prev.push(multiline(2, 120, Twip(240), BreakControl::default()));
        prev.extend((3..=40).map(|i| paragraph(i as u64, Twip(400))));
        let mut new = prev.clone();
        new[1] = multiline(2, 80, Twip(240), BreakControl::default());
        golden(&prev, &new, &config);
    }

    #[test]
    fn incremental_equals_full_with_keep_next_groups_around_the_edit() {
        let config = letter_config();
        let mut prev = Vec::new();
        for i in 0..60u64 {
            if i % 5 == 0 {
                prev.push(paragraph_with(i * 2 + 1, Twip(300), with(false, true)));
            } else {
                prev.push(paragraph(i * 2 + 1, Twip(400)));
            }
        }
        let mut new = prev.clone();
        new[31] = paragraph(63, Twip(900));
        golden(&prev, &new, &config);
    }

    #[test]
    fn incremental_equals_full_for_an_identity_edit() {
        let config = letter_config();
        let prev = galley(120, Twip(400));
        let new = prev.clone();
        golden(&prev, &new, &config);
    }

    #[test]
    fn incremental_falls_back_to_full_when_geometry_changes() {
        let config = letter_config();
        let prev = galley(120, Twip(400));
        let prev_layout = paginate(&prev, &config);
        let mut new = prev.clone();
        new[10] = paragraph(11, Twip(800));
        let taller = PageConfig {
            page_size: Size::new(Twip(12_240), Twip(20_000)),
            ..config
        };
        let inc = repaginate(&prev_layout, &prev, &new, &taller);
        assert_eq!(inc, paginate(&new, &taller));
    }

    #[test]
    fn incremental_equals_full_editing_after_a_page_straddling_keepnext_heading() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let filler = paragraph(1, Twip(content_h - 500));
        let heading = paragraph_with(2, Twip(300), with(false, true));
        let prev = vec![
            filler.clone(),
            heading.clone(),
            paragraph(3, Twip(400)),
            paragraph(4, Twip(400)),
        ];
        let new = vec![
            filler,
            heading,
            paragraph(3, Twip(100)),
            paragraph(4, Twip(400)),
        ];
        golden(&prev, &new, &config);
    }

    #[test]
    fn incremental_equals_full_when_the_whole_tail_reflows() {
        let config = letter_config();
        let prev = galley(400, Twip(431));
        let mut new = prev.clone();
        new[3] = paragraph(4, Twip(431 + 137));
        golden(&prev, &new, &config);
    }

    #[test]
    fn stabilization_halt_bounds_work_for_an_edit_near_the_top() {
        let config = letter_config();
        let prev = galley_anchored(300, Twip(400), 20);
        let mut new = prev.clone();
        new[1] = paragraph(2, Twip(1_200));
        let stats = golden(&prev, &new, &config);
        assert_eq!(
            stats.reused_prefix, 0,
            "the edit is on the first page: {stats:?}"
        );
        assert!(
            stats.reused_tail > 0,
            "the tail is reused via the stabilization halt: {stats:?}"
        );
        assert!(
            stats.reflowed <= 3,
            "an edit near the top re-flows only a handful of pages, not the whole \
             document: {stats:?}"
        );
    }

    #[test]
    fn stabilization_halt_survives_fragment_insertion_upstream() {
        let config = letter_config();
        let prev = galley_anchored(300, Twip(400), 20);
        let mut new = prev.clone();
        new.insert(2, paragraph(10_100, Twip(400)));
        let stats = golden(&prev, &new, &config);
        assert!(
            stats.reused_tail > 0,
            "index-from-end keying reuses the tail across an insertion: {stats:?}"
        );
    }

    #[test]
    fn incremental_equals_full_editing_above_a_paragraph_that_spans_a_page_break() {
        let config = letter_config();
        let mut prev: Vec<BlockFragment> = (1..=30).map(|i| paragraph(i, Twip(400))).collect();
        prev.push(multiline(100, 120, Twip(240), BreakControl::default()));
        prev.extend((31..=40).map(|i| paragraph(i, Twip(400))));
        let mut new = prev.clone();
        new[5] = paragraph(6, Twip(760));
        golden(&prev, &new, &config);
    }

    use crate::docs::layout::block::{
        CellBorders, CellContentMargins, CellFragment, CellVAlign, CellVerticalMerge,
    };

    fn tnode(id: u64) -> NodeId {
        NodeId::from_parts(id, 1).unwrap()
    }

    fn cell_of(id: u64, blocks: Vec<BlockFragment>) -> CellFragment {
        CellFragment {
            rotation: None,
            id: tnode(id),
            grid_span: 1,
            x: Twip::ZERO,
            width: Twip(3000),
            cell_spacing: Default::default(),
            blocks,
            margins: CellContentMargins::default(),
            vertical_alignment: CellVAlign::default(),
            vertical_merge: CellVerticalMerge::None,
            borders: CellBorders::default(),
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading: None,
        }
    }

    fn table_row(
        id: u64,
        table: u64,
        cells: Vec<CellFragment>,
        can_split: bool,
        header: bool,
    ) -> BlockFragment {
        let height = BlockFragment::cells_content_height(&cells);
        BlockFragment::TableRow {
            id: tnode(id),
            table: tnode(table),
            cells,
            height,
            can_split,
            header,
            merge_keep_next: false,
            clip: false,
        }
    }

    #[test]
    fn a_cant_split_row_taller_than_the_remaining_space_moves_whole() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let filler = paragraph(1, Twip(content_h - 500));
        let row = table_row(
            2,
            500,
            vec![cell_of(3, vec![paragraph(4, Twip(1000))])],
            false,
            false,
        );
        let layout = paginate(&[filler, row], &config);
        assert_eq!(layout.page_count(), 2, "the row moved to a second page");
        assert_eq!(
            layout.pages[0].placed.len(),
            1,
            "only the filler is on page 1"
        );
        let page2 = &layout.pages[1];
        assert_eq!(page2.placed.len(), 1);
        assert_eq!(
            page2.placed[0].fragment.height(),
            Twip(1000),
            "the row is intact"
        );
    }

    #[test]
    fn a_vertical_merge_group_moves_whole_when_only_part_fits() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let filler = paragraph(1, Twip(content_h - 700));
        let mut restart = table_row(
            2,
            500,
            vec![cell_of(3, vec![paragraph(4, Twip(500))])],
            true,
            false,
        );
        let BlockFragment::TableRow {
            merge_keep_next, ..
        } = &mut restart
        else {
            unreachable!()
        };
        *merge_keep_next = true;
        let continuation = table_row(
            5,
            500,
            vec![cell_of(6, vec![paragraph(7, Twip(500))])],
            true,
            false,
        );

        let layout = paginate(&[filler, restart, continuation], &config);
        assert_eq!(layout.page_count(), 2);
        assert_eq!(
            layout.pages[0].placed.len(),
            1,
            "neither half of the merge remains below the filler"
        );
        assert_eq!(
            layout.pages[1].placed.len(),
            2,
            "both physical rows move together"
        );
        assert_eq!(layout.pages[1].placed[0].fragment.node_id(), tnode(2));
        assert_eq!(layout.pages[1].placed[1].fragment.node_id(), tnode(5));
    }

    #[test]
    fn a_moved_vertical_merge_group_reserves_its_repeated_table_header() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let header = table_row(
            1,
            500,
            vec![cell_of(2, vec![paragraph(3, Twip(300))])],
            false,
            true,
        );
        let body = table_row(
            4,
            500,
            vec![cell_of(5, vec![paragraph(6, Twip(content_h - 1000))])],
            false,
            false,
        );
        let mut restart = table_row(
            7,
            500,
            vec![cell_of(8, vec![paragraph(9, Twip(600))])],
            true,
            false,
        );
        let BlockFragment::TableRow {
            merge_keep_next, ..
        } = &mut restart
        else {
            unreachable!()
        };
        *merge_keep_next = true;
        let continuation = table_row(
            10,
            500,
            vec![cell_of(11, vec![paragraph(12, Twip(600))])],
            true,
            false,
        );

        let layout = paginate(&[header, body, restart, continuation], &config);
        assert_eq!(layout.page_count(), 2);
        assert_eq!(
            layout.pages[1].placed.len(),
            3,
            "the repeated header and both merge rows share page two"
        );
        assert_eq!(layout.pages[1].placed[0].fragment.node_id(), tnode(1));
        assert_eq!(layout.pages[1].placed[1].fragment.node_id(), tnode(7));
        assert_eq!(layout.pages[1].placed[2].fragment.node_id(), tnode(10));
        assert!(
            layout.pages[1].placed[2].rect.bottom().raw() <= config.content_area().bottom().raw()
        );
    }

    #[test]
    fn an_oversized_vertical_merge_group_overflows_intact_without_looping() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let mut restart = table_row(
            2,
            500,
            vec![cell_of(3, vec![paragraph(4, Twip(content_h / 2 + 500))])],
            true,
            false,
        );
        let BlockFragment::TableRow {
            merge_keep_next, ..
        } = &mut restart
        else {
            unreachable!()
        };
        *merge_keep_next = true;
        let continuation = table_row(
            5,
            500,
            vec![cell_of(6, vec![paragraph(7, Twip(content_h / 2 + 500))])],
            true,
            false,
        );

        let layout = paginate(&[restart, continuation], &config);
        assert_eq!(layout.page_count(), 1);
        assert_eq!(layout.pages[0].placed.len(), 2);
        assert!(
            layout.pages[0].placed[1].rect.bottom().raw() > config.content_area().bottom().raw(),
            "the explicit fallback is one intact overflowing merged box"
        );
    }

    #[test]
    fn a_table_repeats_its_header_row_on_each_continuation_page() {
        let config = letter_config();
        let header = table_row(
            10,
            5,
            vec![cell_of(11, vec![paragraph(12, Twip(300))])],
            false,
            true,
        );
        let mut frags = vec![header];
        for i in 0..20u64 {
            frags.push(table_row(
                100 + i,
                5,
                vec![cell_of(200 + i, vec![paragraph(300 + i, Twip(1000))])],
                true,
                false,
            ));
        }
        let layout = paginate(&frags, &config);
        assert!(layout.page_count() >= 2, "the table spans multiple pages");
        let header_id = tnode(10);
        assert_eq!(
            layout.pages[0].placed[0].fragment.node_id(),
            header_id,
            "the header leads page 1"
        );
        let page2 = &layout.pages[1];
        let first = &page2.placed[0].fragment;
        assert_eq!(first.node_id(), header_id, "the header repeats atop page 2");
        assert!(
            matches!(first, BlockFragment::TableRow { header: true, .. }),
            "the repeated fragment is the header row"
        );
        assert_ne!(
            page2.flow.start.fragment, 0,
            "flow provenance skips the repeated header"
        );
    }

    #[test]
    fn an_oversized_repeated_header_does_not_hang_pagination() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();

        let header = table_row(
            10,
            5,
            vec![cell_of(11, vec![paragraph(12, Twip(content_h + 1000))])],
            false,
            true,
        );
        let mut frags = vec![header];
        for i in 0..3u64 {
            frags.push(table_row(
                100 + i,
                5,
                vec![cell_of(200 + i, vec![paragraph(300 + i, Twip(1000))])],
                true,
                false,
            ));
        }

        let layout = paginate(&frags, &config);
        assert!(
            layout.page_count() <= 8,
            "pagination must stay bounded, got {} pages",
            layout.page_count()
        );
        let placed_body_rows: usize = layout
            .pages
            .iter()
            .flat_map(|page| page.placed.iter())
            .filter(|p| matches!(p.fragment, BlockFragment::TableRow { header: false, .. }))
            .count();
        assert_eq!(placed_body_rows, 3, "no body row is lost");
    }

    #[test]
    fn a_tall_table_row_splits_across_pages() {
        let config = letter_config();
        let content_h = config.content_area().size.height.raw();
        let row = table_row(
            20,
            5,
            vec![cell_of(
                21,
                vec![multiline(22, 120, Twip(240), BreakControl::default())],
            )],
            true,
            false,
        );
        let layout = paginate(&[row], &config);
        assert!(layout.page_count() >= 3, "the tall row splits over pages");
        let mut total_lines = 0;
        for page in &layout.pages {
            let used: i32 = page.placed.iter().map(|p| p.rect.size.height.raw()).sum();
            assert!(used <= content_h, "a page never overfills");
            for placed in &page.placed {
                let BlockFragment::TableRow { cells, .. } = &placed.fragment else {
                    panic!("expected a table row");
                };
                for cell in cells {
                    for block in &cell.blocks {
                        if let BlockFragment::Paragraph { lines, .. } = block {
                            total_lines += lines.lines.len();
                        }
                    }
                }
            }
        }
        assert_eq!(total_lines, 120, "no lines are lost when the row splits");
    }

    #[test]
    fn a_margined_split_cell_cannot_overpaint_successor_rows() {
        let config = letter_config();
        let mut tall_paragraph = multiline(22, 120, Twip(240), BreakControl::default());
        if let BlockFragment::Paragraph { lines, .. } = &mut tall_paragraph {
            lines.lines[70].images.push(InlineImage {
                opacity: None,
                media: "word/media/continuation.png".into(),
                origin: Point::new(Twip(20), Twip(70 * 240 + 20)),
                size: Size::new(Twip(80), Twip(80)),
                crop: None,
                transform: InlineTransform::default(),
            });
        }
        let mut tall_cell = cell_of(21, vec![tall_paragraph]);
        tall_cell.margins.top = Twip(120);
        tall_cell.margins.bottom = Twip(180);
        let row = table_row(20, 5, vec![tall_cell], true, false);
        let next = table_row(
            23,
            5,
            vec![cell_of(24, vec![paragraph(25, Twip(400))])],
            true,
            false,
        );
        let after_next = table_row(
            26,
            5,
            vec![cell_of(27, vec![paragraph(28, Twip(400))])],
            true,
            false,
        );

        let layout = paginate(&[row, next, after_next], &config);
        assert!(layout.page_count() >= 3);
        for page in &layout.pages {
            for pair in page.placed.windows(2) {
                assert!(
                    pair[0].rect.bottom().raw() <= pair[1].rect.origin.y.raw(),
                    "successor rows must start below the preceding row chunk"
                );
            }
            for placed in &page.placed {
                let BlockFragment::TableRow { cells, height, .. } = &placed.fragment else {
                    continue;
                };
                for cell in cells.iter().filter(|cell| !cell.blocks.is_empty()) {
                    assert!(
                        cell.occupied_height().raw() <= height.raw(),
                        "the row chunk must contain its content and cloned margins"
                    );
                    for block in &cell.blocks {
                        let BlockFragment::Paragraph { lines, .. } = block else {
                            continue;
                        };
                        for image in lines.lines.iter().flat_map(|line| &line.images) {
                            assert!(
                                image.origin.y.raw() + image.size.height.raw()
                                    <= lines.height().raw(),
                                "a continuation image must stay in its paragraph slice"
                            );
                        }
                    }
                }
            }
        }
        let placed_ids: Vec<_> = layout
            .pages
            .iter()
            .flat_map(|page| &page.placed)
            .map(|placed| placed.fragment.node_id())
            .collect();
        assert!(placed_ids.contains(&tnode(23)));
        assert!(placed_ids.contains(&tnode(26)));
    }
}
