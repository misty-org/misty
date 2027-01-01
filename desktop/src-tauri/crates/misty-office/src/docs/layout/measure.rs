use crate::docs::model::NodeId;
use crate::docs::model::v1::SectionId;

use crate::docs::layout::block::BlockFragment;
use crate::docs::layout::block::BreakControl;
use crate::docs::layout::block::CellFragment;
use crate::docs::layout::model::ModelPos;
use crate::docs::layout::page::FlowSpan;
use crate::docs::layout::page::Page;
use crate::docs::layout::page::PlacedFragment;
use crate::docs::layout::paginate::PageConfig;
use crate::docs::layout::units::Rect;
use crate::docs::layout::units::Size;
use crate::docs::layout::units::Twip;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LineMeasure {
    pub height: Twip,
    pub page_break_after: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CellMeasure {
    pub blocks: Vec<FragmentMeasure>,
    pub vertical_margins: Twip,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RowMeasure {
    pub id: NodeId,
    pub table: NodeId,
    pub cells: Vec<CellMeasure>,
    pub height: Twip,
    pub can_split: bool,
    pub header: bool,
    pub merge_keep_next: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FragmentMeasure {
    Paragraph {
        lines: Box<[LineMeasure]>,
        space_before: Twip,
        space_after: Twip,
        break_control: BreakControl,
        id: NodeId,
    },
    TableRow(Box<RowMeasure>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RowInfo {
    pub id: NodeId,
    pub table: NodeId,
    pub can_split: bool,
    pub header: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageOutline {
    pub number: u32,
    pub section: SectionId,
    pub page_size: Size,
    pub content_area: Rect,
    pub start: ModelPos,
    pub end: ModelPos,
    pub flow: FlowSpan,
}

impl PageOutline {
    #[must_use]
    pub fn of(page: &Page) -> Self {
        Self {
            number: page.number,
            section: page.section,
            page_size: page.page_size,
            content_area: page.content_area,
            start: page.start,
            end: page.end,
            flow: page.flow,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeasureLayout {
    pub pages: Vec<PageOutline>,
    pub checkpoints: Vec<crate::docs::layout::paginate::Checkpoint>,
}

impl FragmentMeasure {
    #[must_use]
    pub fn of(fragment: &BlockFragment) -> Self {
        match fragment {
            BlockFragment::Paragraph {
                id,
                lines,
                box_metrics,
                break_control,
                ..
            } => Self::Paragraph {
                lines: lines
                    .lines
                    .iter()
                    .map(|line| LineMeasure {
                        height: line.height,
                        page_break_after: line.page_break_after,
                    })
                    .collect(),
                space_before: box_metrics.space_before,
                space_after: box_metrics.space_after,
                break_control: *break_control,
                id: *id,
            },
            BlockFragment::TableRow {
                id,
                table,
                cells,
                height,
                can_split,
                header,
                merge_keep_next,
                ..
            } => Self::TableRow(Box::new(RowMeasure {
                id: *id,
                table: *table,
                cells: cells.iter().map(CellMeasure::of).collect(),
                height: *height,
                can_split: *can_split,
                header: *header,
                merge_keep_next: *merge_keep_next,
            })),
        }
    }
}

impl CellMeasure {
    #[must_use]
    pub fn of(cell: &CellFragment) -> Self {
        Self {
            blocks: cell.blocks.iter().map(FragmentMeasure::of).collect(),
            vertical_margins: cell.vertical_insets(),
        }
    }
}

#[must_use]
pub fn measure_galley(fragments: &[BlockFragment]) -> Vec<FragmentMeasure> {
    fragments.iter().map(FragmentMeasure::of).collect()
}

pub trait Paginable: Clone + Sized {
    type Cell: PaginableCell<Fragment = Self>;
    type Placed;
    type Page;

    fn height(&self) -> Twip;

    fn break_control(&self) -> BreakControl;

    fn node_id(&self) -> NodeId;

    fn is_vertical_merge_row(&self) -> bool;

    fn row_info(&self) -> Option<RowInfo>;

    fn cells(&self) -> &[Self::Cell];

    fn line_count(&self) -> usize;

    fn line_height(&self, index: usize) -> Twip;

    fn line_page_break_after(&self, index: usize) -> bool;

    fn space_before(&self) -> Twip;

    fn space_after(&self) -> Twip;

    fn slice_paragraph(&self, range: core::ops::Range<usize>) -> Self;

    fn row_chunk(&self, cells: Vec<Self::Cell>, height: Twip) -> Self;

    fn into_placed(self, rect: Rect, section: SectionId) -> Self::Placed;

    fn build_page(
        index: usize,
        config: &PageConfig,
        content: Rect,
        placed: Vec<Self::Placed>,
        flow: FlowSpan,
    ) -> Self::Page;

    fn any_line_page_break_after(&self) -> bool {
        (0..self.line_count()).any(|i| self.line_page_break_after(i))
    }
}

pub trait PaginableCell: Clone + Sized {
    type Fragment: Paginable<Cell = Self>;

    fn blocks(&self) -> &[Self::Fragment];

    fn with_blocks(&self, blocks: Vec<Self::Fragment>) -> Self;

    fn vertical_margins(&self) -> Twip;

    fn occupied_height(&self) -> Twip;
}

#[must_use]
pub fn cells_content_height<C: PaginableCell>(cells: &[C]) -> Twip {
    cells
        .iter()
        .map(PaginableCell::occupied_height)
        .max()
        .unwrap_or(Twip::ZERO)
}

impl Paginable for BlockFragment {
    type Cell = CellFragment;
    type Placed = PlacedFragment;
    type Page = Page;

    fn height(&self) -> Twip {
        BlockFragment::height(self)
    }

    fn break_control(&self) -> BreakControl {
        BlockFragment::break_control(self)
    }

    fn node_id(&self) -> NodeId {
        BlockFragment::node_id(self)
    }

    fn is_vertical_merge_row(&self) -> bool {
        BlockFragment::is_vertical_merge_row(self)
    }

    fn row_info(&self) -> Option<RowInfo> {
        match self {
            BlockFragment::Paragraph { .. } => None,
            BlockFragment::TableRow {
                id,
                table,
                can_split,
                header,
                ..
            } => Some(RowInfo {
                id: *id,
                table: *table,
                can_split: *can_split,
                header: *header,
            }),
        }
    }

    fn cells(&self) -> &[CellFragment] {
        match self {
            BlockFragment::Paragraph { .. } => &[],
            BlockFragment::TableRow { cells, .. } => cells,
        }
    }

    fn line_count(&self) -> usize {
        match self {
            BlockFragment::Paragraph { lines, .. } => lines.lines.len(),
            BlockFragment::TableRow { .. } => 0,
        }
    }

    fn line_height(&self, index: usize) -> Twip {
        match self {
            BlockFragment::Paragraph { lines, .. } => lines.lines[index].height,
            BlockFragment::TableRow { .. } => Twip::ZERO,
        }
    }

    fn line_page_break_after(&self, index: usize) -> bool {
        match self {
            BlockFragment::Paragraph { lines, .. } => lines.lines[index].page_break_after,
            BlockFragment::TableRow { .. } => false,
        }
    }

    fn space_before(&self) -> Twip {
        match self {
            BlockFragment::Paragraph { box_metrics, .. } => box_metrics.space_before,
            BlockFragment::TableRow { .. } => Twip::ZERO,
        }
    }

    fn space_after(&self) -> Twip {
        match self {
            BlockFragment::Paragraph { box_metrics, .. } => box_metrics.space_after,
            BlockFragment::TableRow { .. } => Twip::ZERO,
        }
    }

    fn slice_paragraph(&self, range: core::ops::Range<usize>) -> Self {
        match self {
            BlockFragment::Paragraph {
                id,
                lines,
                box_metrics,
                break_control,
                decor,
            } => crate::docs::layout::paginate::slice_paragraph(
                *id,
                lines,
                *box_metrics,
                *break_control,
                *decor,
                range,
            ),
            BlockFragment::TableRow { .. } => self.clone(),
        }
    }

    fn row_chunk(&self, cells: Vec<CellFragment>, height: Twip) -> Self {
        match self.row_info() {
            Some(info) => crate::docs::layout::paginate::make_row_chunk(
                info.id,
                info.table,
                cells,
                height,
                info.can_split,
                info.header,
            ),
            None => self.clone(),
        }
    }

    fn into_placed(self, rect: Rect, section: SectionId) -> PlacedFragment {
        PlacedFragment {
            fragment: self,
            rect,
            section: Some(section),
        }
    }

    fn build_page(
        index: usize,
        config: &PageConfig,
        content: Rect,
        placed: Vec<PlacedFragment>,
        flow: FlowSpan,
    ) -> Page {
        crate::docs::layout::paginate::build_page(index, config, content, placed, flow)
    }
}

impl PaginableCell for CellFragment {
    type Fragment = BlockFragment;

    fn blocks(&self) -> &[BlockFragment] {
        &self.blocks
    }

    fn with_blocks(&self, blocks: Vec<BlockFragment>) -> Self {
        CellFragment {
            blocks,
            ..self.clone()
        }
    }

    fn vertical_margins(&self) -> Twip {
        CellFragment::vertical_insets(self)
    }

    fn occupied_height(&self) -> Twip {
        CellFragment::occupied_height(self)
    }
}

impl Paginable for FragmentMeasure {
    type Cell = CellMeasure;
    type Placed = NodeId;
    type Page = PageOutline;

    fn height(&self) -> Twip {
        match self {
            FragmentMeasure::Paragraph {
                lines,
                space_before,
                space_after,
                ..
            } => {
                let content = lines.iter().fold(Twip::ZERO, |acc, line| acc + line.height);
                *space_before + content + *space_after
            }
            FragmentMeasure::TableRow(row) => row.height,
        }
    }

    fn break_control(&self) -> BreakControl {
        match self {
            FragmentMeasure::Paragraph { break_control, .. } => *break_control,
            FragmentMeasure::TableRow(row) => BreakControl {
                keep_next: row.merge_keep_next,
                ..BreakControl::default()
            },
        }
    }

    fn node_id(&self) -> NodeId {
        match self {
            FragmentMeasure::Paragraph { id, .. } => *id,
            FragmentMeasure::TableRow(row) => row.id,
        }
    }

    fn is_vertical_merge_row(&self) -> bool {
        matches!(self, FragmentMeasure::TableRow(row) if row.merge_keep_next)
    }

    fn row_info(&self) -> Option<RowInfo> {
        match self {
            FragmentMeasure::Paragraph { .. } => None,
            FragmentMeasure::TableRow(row) => Some(RowInfo {
                id: row.id,
                table: row.table,
                can_split: row.can_split,
                header: row.header,
            }),
        }
    }

    fn cells(&self) -> &[CellMeasure] {
        match self {
            FragmentMeasure::Paragraph { .. } => &[],
            FragmentMeasure::TableRow(row) => &row.cells,
        }
    }

    fn line_count(&self) -> usize {
        match self {
            FragmentMeasure::Paragraph { lines, .. } => lines.len(),
            FragmentMeasure::TableRow(_) => 0,
        }
    }

    fn line_height(&self, index: usize) -> Twip {
        match self {
            FragmentMeasure::Paragraph { lines, .. } => lines[index].height,
            FragmentMeasure::TableRow(_) => Twip::ZERO,
        }
    }

    fn line_page_break_after(&self, index: usize) -> bool {
        match self {
            FragmentMeasure::Paragraph { lines, .. } => lines[index].page_break_after,
            FragmentMeasure::TableRow(_) => false,
        }
    }

    fn space_before(&self) -> Twip {
        match self {
            FragmentMeasure::Paragraph { space_before, .. } => *space_before,
            FragmentMeasure::TableRow(_) => Twip::ZERO,
        }
    }

    fn space_after(&self) -> Twip {
        match self {
            FragmentMeasure::Paragraph { space_after, .. } => *space_after,
            FragmentMeasure::TableRow(_) => Twip::ZERO,
        }
    }

    fn slice_paragraph(&self, range: core::ops::Range<usize>) -> Self {
        match self {
            FragmentMeasure::Paragraph {
                lines,
                space_before,
                space_after,
                break_control,
                id,
            } => {
                let is_head = range.start == 0;
                let is_tail = range.end == lines.len();
                FragmentMeasure::Paragraph {
                    lines: lines[range].into(),
                    space_before: if is_head { *space_before } else { Twip::ZERO },
                    space_after: if is_tail { *space_after } else { Twip::ZERO },
                    break_control: *break_control,
                    id: *id,
                }
            }
            FragmentMeasure::TableRow(_) => self.clone(),
        }
    }

    fn row_chunk(&self, cells: Vec<CellMeasure>, height: Twip) -> Self {
        match self {
            FragmentMeasure::Paragraph { .. } => self.clone(),
            FragmentMeasure::TableRow(row) => FragmentMeasure::TableRow(Box::new(RowMeasure {
                id: row.id,
                table: row.table,
                cells,
                height,
                can_split: row.can_split,
                header: row.header,
                merge_keep_next: false,
            })),
        }
    }

    fn into_placed(self, _rect: Rect, _section: SectionId) -> NodeId {
        self.node_id()
    }

    fn build_page(
        index: usize,
        config: &PageConfig,
        content: Rect,
        placed: Vec<NodeId>,
        flow: FlowSpan,
    ) -> PageOutline {
        let start = ModelPos::new(*placed.first().expect("a page has content"), 0);
        let end = ModelPos::new(*placed.last().expect("a page has content"), 0);
        PageOutline {
            number: (index + 1) as u32,
            section: config.section,
            page_size: config.page_size,
            content_area: content,
            start,
            end,
            flow,
        }
    }
}

impl PaginableCell for CellMeasure {
    type Fragment = FragmentMeasure;

    fn blocks(&self) -> &[FragmentMeasure] {
        &self.blocks
    }

    fn with_blocks(&self, blocks: Vec<FragmentMeasure>) -> Self {
        CellMeasure {
            blocks,
            vertical_margins: self.vertical_margins,
        }
    }

    fn vertical_margins(&self) -> Twip {
        self.vertical_margins
    }

    fn occupied_height(&self) -> Twip {
        self.blocks
            .iter()
            .map(Paginable::height)
            .fold(self.vertical_margins, |a, h| a + h)
    }
}

pub trait GalleySink {
    fn push(&mut self, fragment: BlockFragment);

    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn stacked_height(&self) -> Twip;

    fn zero_space_before(&mut self, index: usize);

    fn zero_space_after(&mut self, index: usize);

    fn mark_block(&mut self) {}
}

pub(crate) fn collapse_space_before(fragment: &mut BlockFragment) {
    if let BlockFragment::Paragraph {
        box_metrics, decor, ..
    } = fragment
    {
        box_metrics.space_before = decor.band_before();
    }
}

pub(crate) fn collapse_space_after(fragment: &mut BlockFragment) {
    if let BlockFragment::Paragraph {
        box_metrics, decor, ..
    } = fragment
    {
        box_metrics.space_after = decor.band_after();
    }
}

impl GalleySink for Vec<BlockFragment> {
    fn push(&mut self, fragment: BlockFragment) {
        Vec::push(self, fragment);
    }

    fn len(&self) -> usize {
        Vec::len(self)
    }

    fn stacked_height(&self) -> Twip {
        self.iter()
            .map(BlockFragment::height)
            .fold(Twip::ZERO, |a, h| a + h)
    }

    fn zero_space_before(&mut self, index: usize) {
        collapse_space_before(&mut self[index]);
    }

    fn zero_space_after(&mut self, index: usize) {
        collapse_space_after(&mut self[index]);
    }
}

const MEASURE_SINK_LOOKBACK: usize = 2;

#[derive(Debug, Default)]
pub struct MeasureSink {
    measures: Vec<FragmentMeasure>,
    pending_base: usize,
    pending: Vec<BlockFragment>,
    committed_height: Twip,
    block_marks: Vec<u32>,
}

impl MeasureSink {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn shaped_len(&self) -> usize {
        self.pending.len()
    }

    #[must_use]
    pub fn finish(mut self) -> Vec<FragmentMeasure> {
        self.drain_to(0);
        self.measures
    }

    #[must_use]
    pub fn finish_with_block_marks(mut self) -> (Vec<FragmentMeasure>, Vec<u32>) {
        self.drain_to(0);
        (self.measures, self.block_marks)
    }

    fn drain_to(&mut self, keep: usize) {
        while self.pending.len() > keep {
            let fragment = self.pending.remove(0);
            self.committed_height = self.committed_height + fragment.height();
            self.measures.push(FragmentMeasure::of(&fragment));
            self.pending_base += 1;
        }
    }

    fn pending_mut(&mut self, index: usize) -> &mut BlockFragment {
        let slot = index
            .checked_sub(self.pending_base)
            .filter(|slot| *slot < self.pending.len());
        let Some(slot) = slot else {
            panic!(
                "the measure sink was asked to mutate galley fragment {index}, which it has \
                 already projected and dropped; the flow engine's retroactive mutation must \
                 stay within the last {MEASURE_SINK_LOOKBACK} fragments (see `GalleySink`)"
            );
        };
        &mut self.pending[slot]
    }
}

impl GalleySink for MeasureSink {
    fn push(&mut self, fragment: BlockFragment) {
        self.pending.push(fragment);
        self.drain_to(MEASURE_SINK_LOOKBACK);
    }

    fn len(&self) -> usize {
        self.pending_base + self.pending.len()
    }

    fn stacked_height(&self) -> Twip {
        self.pending
            .iter()
            .map(BlockFragment::height)
            .fold(self.committed_height, |a, h| a + h)
    }

    fn zero_space_before(&mut self, index: usize) {
        collapse_space_before(self.pending_mut(index));
    }

    fn zero_space_after(&mut self, index: usize) {
        collapse_space_after(self.pending_mut(index));
    }

    fn mark_block(&mut self) {
        self.block_marks.push(self.len() as u32);
    }
}

#[derive(Debug)]
pub struct WindowSink {
    offset: usize,
    keep: core::ops::Range<usize>,
    out: Vec<BlockFragment>,
    first_kept: Option<usize>,
    pending_base: usize,
    pending: Vec<BlockFragment>,
    committed_height: Twip,
}

impl WindowSink {
    #[must_use]
    pub fn new(offset: usize, keep: core::ops::Range<usize>) -> Self {
        Self {
            offset,
            keep,
            out: Vec::new(),
            first_kept: None,
            pending_base: 0,
            pending: Vec::new(),
            committed_height: Twip::ZERO,
        }
    }

    #[must_use]
    pub fn base(&self) -> u32 {
        self.first_kept.unwrap_or(self.keep.start) as u32
    }

    #[must_use]
    pub fn finish(mut self) -> (Vec<BlockFragment>, u32) {
        self.drain_to(0);
        let base = self.base();
        (self.out, base)
    }

    fn drain_to(&mut self, keep: usize) {
        while self.pending.len() > keep {
            let fragment = self.pending.remove(0);
            self.committed_height = self.committed_height + fragment.height();
            let absolute = self.offset + self.pending_base;
            self.pending_base += 1;
            if self.keep.contains(&absolute) {
                if self.first_kept.is_none() {
                    self.first_kept = Some(absolute);
                }
                self.out.push(fragment);
            }
        }
    }

    fn pending_mut(&mut self, index: usize) -> &mut BlockFragment {
        let local = index.checked_sub(self.offset);
        let slot = local
            .and_then(|local| local.checked_sub(self.pending_base))
            .filter(|slot| *slot < self.pending.len());
        let Some(slot) = slot else {
            panic!(
                "the window sink was asked to mutate galley fragment {index}, which it has \
                 already passed; the flow engine's retroactive mutation must stay within \
                 the last {MEASURE_SINK_LOOKBACK} fragments (see `GalleySink`)"
            );
        };
        &mut self.pending[slot]
    }
}

impl GalleySink for WindowSink {
    fn push(&mut self, fragment: BlockFragment) {
        self.pending.push(fragment);
        self.drain_to(MEASURE_SINK_LOOKBACK);
    }

    fn len(&self) -> usize {
        self.pending_base + self.pending.len()
    }

    fn stacked_height(&self) -> Twip {
        self.pending
            .iter()
            .map(BlockFragment::height)
            .fold(self.committed_height, |a, h| a + h)
    }

    fn zero_space_before(&mut self, index: usize) {
        let absolute = self.offset + index;
        collapse_space_before(self.pending_mut(absolute));
    }

    fn zero_space_after(&mut self, index: usize) {
        let absolute = self.offset + index;
        collapse_space_after(self.pending_mut(absolute));
    }
}
