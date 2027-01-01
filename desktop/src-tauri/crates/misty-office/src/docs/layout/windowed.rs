use crate::docs::model::v1::BlockNode;
use crate::docs::model::v1::Document;
use crate::docs::model::v1::NoteId;
use crate::docs::model::v1::NoteKind;

use crate::docs::layout::anchor::document_has_anchored_object;
use crate::docs::layout::document_layout::LayoutView;
use crate::docs::layout::document_layout::SectionPlan;
use crate::docs::layout::document_layout::apply_page_vertical_alignment;
use crate::docs::layout::document_layout::blocks_with_endnotes;
use crate::docs::layout::document_layout::build_section_plans;
use crate::docs::layout::document_layout::mirrored_page_config;
use crate::docs::layout::document_layout::referenced_endnotes;
use crate::docs::layout::flow::MeasureResume;
use crate::docs::layout::flow::NoteFlow;
use crate::docs::layout::flow::ReviewView;
use crate::docs::layout::flow::build_measures_for_blocks_resumed;
use crate::docs::layout::flow::flow_body_range;
use crate::docs::layout::flow::single_section_line_grid;
use crate::docs::layout::fold::FoldSet;
use crate::docs::layout::incremental::PageRange;
use crate::docs::layout::incremental::ViewportLayout;
use crate::docs::layout::incremental::VisiblePage;
use crate::docs::layout::measure::FragmentMeasure;
use crate::docs::layout::measure::PageOutline;
use crate::docs::layout::note_numbering::NoteLabels;
use crate::docs::layout::note_numbering::resolve_note_labels;
use crate::docs::layout::note_numbering::visit_block_note_refs;
use crate::docs::layout::page::Page;
use crate::docs::layout::page_border::resolve_page_borders;
use crate::docs::layout::paginate::Checkpoint;
use crate::docs::layout::paginate::DEFAULT_CHECKPOINT_INTERVAL;
use crate::docs::layout::paginate::PageConfig;
use crate::docs::layout::paginate::page_number_label_at;
use crate::docs::layout::paginate::paginate_from_based;
use crate::docs::layout::paginate::paginate_measures;
use crate::docs::layout::paginate::paginate_measures_from;
use crate::docs::layout::paginate::resolve_fields_labeled_with_total;
use crate::docs::layout::running::place_running_content_on_page;
use crate::docs::layout::text::LineShaper;
use crate::docs::layout::units::Twip;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum NotWindowable {
    MultipleSections,
    MultipleColumns,
    BodyFootnotes,
    NotesRestartEachPage,
    AnchoredFloats,
    LineNumbering,
}

impl NotWindowable {
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Self::MultipleSections => "the document has more than one section",
            Self::MultipleColumns => "the section is multi-column",
            Self::BodyFootnotes => "the body references footnotes",
            Self::NotesRestartEachPage => "notes restart numbering on each page",
            Self::AnchoredFloats => "the document anchors a floating object",
            Self::LineNumbering => "the section numbers lines in the margin",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlowResume {
    AnyBlock,
    FromStart,
}

#[derive(Clone, Debug)]
pub struct DocumentMeasures {
    pub pages: Vec<PageOutline>,
    pub checkpoints: Vec<Checkpoint>,
    block_starts: Vec<u32>,
    fragment_count: usize,
    config: PageConfig,
    plan: SectionPlan,
    content_width: Twip,
    resume: FlowResume,
    labels: NoteLabels,
    endnotes: Vec<NoteId>,
    total_blocks: usize,
    committed_blocks: usize,
    resume_block: usize,
    numbering: MeasureResume,
    tail: Vec<FragmentMeasure>,
    tail_base: u32,
}

impl DocumentMeasures {
    #[must_use]
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.committed_blocks >= self.total_blocks
    }

    #[must_use]
    pub const fn progress(&self) -> (usize, usize) {
        (self.committed_blocks, self.total_blocks)
    }

    #[must_use]
    pub fn estimated_page_count(&self) -> usize {
        if self.is_complete() || self.committed_blocks == 0 {
            return self.pages.len();
        }
        let scaled =
            (self.pages.len() as u128 * self.total_blocks as u128) / self.committed_blocks as u128;
        usize::try_from(scaled)
            .unwrap_or(usize::MAX)
            .max(self.pages.len() + 1)
    }

    #[must_use]
    pub fn config(&self) -> &PageConfig {
        &self.config
    }

    #[must_use]
    pub fn resume(&self) -> FlowResume {
        self.resume
    }
}

pub fn measure_document(
    document: &Document,
    shaper: &dyn LineShaper,
) -> Result<DocumentMeasures, NotWindowable> {
    measure_document_prefix(document, shaper, usize::MAX)
}

pub fn measure_document_prefix(
    document: &Document,
    shaper: &dyn LineShaper,
    block_budget: usize,
) -> Result<DocumentMeasures, NotWindowable> {
    let sections = &document.definitions().sections;
    if sections.len() > 1 {
        return Err(NotWindowable::MultipleSections);
    }
    if sections.iter().any(|section| section.columns.count > 1) {
        return Err(NotWindowable::MultipleColumns);
    }
    if body_has_footnote_reference(document.body()) {
        return Err(NotWindowable::BodyFootnotes);
    }
    if document_has_anchored_object(document) {
        return Err(NotWindowable::AnchoredFloats);
    }
    if sections
        .iter()
        .any(|section| !section.line_numbering.is_empty())
    {
        return Err(NotWindowable::LineNumbering);
    }
    let labels = resolve_note_labels(document, None);
    if labels.restarts_each_page() {
        return Err(NotWindowable::NotesRestartEachPage);
    }

    let plans = build_section_plans(document, shaper, &labels, LayoutView::Paged);
    let config = plans[0].config;
    let content_width = config.content_area().size.width;

    let endnotes = referenced_endnotes(document.body());
    let blocks = blocks_with_endnotes(document, document.body(), &endnotes);
    let mut measures = DocumentMeasures {
        pages: Vec::new(),
        checkpoints: Vec::new(),
        block_starts: Vec::new(),
        fragment_count: 0,
        config,
        plan: plans.into_iter().next().expect("one section, one plan"),
        content_width,
        resume: classify_resume(&blocks),
        labels,
        endnotes,
        total_blocks: blocks.len(),
        committed_blocks: 0,
        resume_block: 0,
        numbering: MeasureResume::default(),
        tail: Vec::new(),
        tail_base: 0,
    };
    measure_chunk(&mut measures, document, shaper, &blocks, block_budget);
    Ok(measures)
}

const MIN_CHUNK_BLOCKS: usize = 1;

pub fn extend_measures(
    measures: &mut DocumentMeasures,
    document: &Document,
    shaper: &dyn LineShaper,
    block_budget: usize,
) -> bool {
    if measures.is_complete() {
        return true;
    }
    let blocks = blocks_with_endnotes(document, document.body(), &measures.endnotes);
    assert_eq!(
        blocks.len(),
        measures.total_blocks,
        "extend_measures was given a different document from the one measured",
    );
    measure_chunk(measures, document, shaper, &blocks, block_budget);
    measures.is_complete()
}

fn measure_chunk(
    measures: &mut DocumentMeasures,
    document: &Document,
    shaper: &dyn LineShaper,
    blocks: &[BlockNode],
    block_budget: usize,
) {
    let from = measures.resume_block;
    let budget = block_budget.max(MIN_CHUNK_BLOCKS);
    let to = measures
        .committed_blocks
        .saturating_add(budget)
        .saturating_add(1)
        .min(blocks.len());
    if to <= from {
        return;
    }
    let (chunk, starts, next_resume) = build_measures_for_blocks_resumed(
        document,
        shaper,
        &blocks[from..to],
        measures.content_width,
        None,
        ReviewView::Editing,
        NoteFlow::with_labels(&measures.labels),
        single_section_line_grid(document),
        &FoldSet::EMPTY,
        crate::docs::layout::flow::MeasureFit::Bleed,
        measures.numbering.clone(),
    );

    let leading = usize::from(from < measures.committed_blocks);
    let reaches_end = to == blocks.len();
    let local_end = (to - from) - usize::from(!reaches_end);
    if local_end <= leading {
        return;
    }

    let first_fragment = starts.get(leading).copied().unwrap_or(0) as usize;
    let last_fragment = starts
        .get(local_end)
        .map_or(chunk.len(), |index| *index as usize);
    let base = measures.fragment_count as u32;
    for local in leading..local_end {
        let start = starts.get(local).copied().unwrap_or(0) as usize;
        measures
            .block_starts
            .push(base + (start - first_fragment) as u32);
    }
    let committed = &chunk[first_fragment..last_fragment];
    measures.tail.extend_from_slice(committed);
    measures.fragment_count += committed.len();
    measures.committed_blocks = from + local_end;
    measures.resume_block = measures.committed_blocks.saturating_sub(1);
    measures.numbering = next_resume;

    repaginate_tail(measures);
}

fn repaginate_tail(measures: &mut DocumentMeasures) {
    let resume_from = measures
        .checkpoints
        .iter()
        .rev()
        .find(|checkpoint| {
            checkpoint.at.fragment >= measures.tail_base
                && checkpoint
                    .table_headers
                    .iter()
                    .all(|index| *index >= measures.tail_base)
        })
        .cloned();

    let layout = match &resume_from {
        Some(checkpoint) => {
            measures.pages.truncate(checkpoint.page_index as usize);
            measures
                .checkpoints
                .retain(|recorded| recorded.page_index <= checkpoint.page_index);
            paginate_measures_from(
                &measures.tail,
                measures.tail_base,
                &measures.config,
                DEFAULT_CHECKPOINT_INTERVAL,
                checkpoint,
            )
        }
        None => {
            debug_assert_eq!(
                measures.tail_base, 0,
                "a tail with no checkpoint is the galley"
            );
            measures.pages.clear();
            measures.checkpoints.clear();
            paginate_measures(
                &measures.tail,
                &measures.config,
                DEFAULT_CHECKPOINT_INTERVAL,
            )
        }
    };
    measures.pages.extend(layout.pages);
    measures.checkpoints.extend(layout.checkpoints);

    if measures.is_complete() {
        measures.tail = Vec::new();
        measures.tail_base = measures.fragment_count as u32;
        return;
    }
    let Some(last) = measures.checkpoints.last() else {
        return;
    };
    let keep_from = last
        .table_headers
        .iter()
        .copied()
        .chain(core::iter::once(last.at.fragment))
        .min()
        .unwrap_or(last.at.fragment);
    if keep_from > measures.tail_base {
        measures
            .tail
            .drain(..(keep_from - measures.tail_base) as usize);
        measures.tail_base = keep_from;
    }
}

fn body_has_footnote_reference(blocks: &[BlockNode]) -> bool {
    let mut found = false;
    for block in blocks {
        visit_block_note_refs(block, &mut |kind, _| {
            if kind == NoteKind::Footnote {
                found = true;
            }
        });
    }
    found
}

fn classify_resume(blocks: &[BlockNode]) -> FlowResume {
    let carries_state = blocks.iter().any(|block| match block {
        BlockNode::Paragraph(paragraph) => {
            paragraph.properties.numbering.is_some()
                || paragraph.properties.contextual_spacing.is_some()
                || paragraph.properties.drop_cap_frame.is_some()
                || paragraph.properties.style_ref.is_some()
        }
        _ => true,
    });
    if carries_state {
        FlowResume::FromStart
    } else {
        FlowResume::AnyBlock
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowPolicy {
    pub budget_bytes: usize,
    pub lead_pages: usize,
}

/// The starting budget: 256 MiB of paint tier.
pub const DEFAULT_PAINT_BUDGET_BYTES: usize = 256 * 1024 * 1024;

pub const DEFAULT_LEAD_PAGES: usize = 2;

impl Default for WindowPolicy {
    fn default() -> Self {
        Self {
            budget_bytes: DEFAULT_PAINT_BUDGET_BYTES,
            lead_pages: DEFAULT_LEAD_PAGES,
        }
    }
}

impl WindowPolicy {
    #[must_use]
    pub fn window_for(&self, visible: PageRange, total_pages: usize) -> PageRange {
        let start = visible.start.saturating_sub(self.lead_pages);
        let end = visible.end.saturating_add(self.lead_pages).min(total_pages);
        PageRange::new(start.min(end), end)
    }
}

#[derive(Clone, Debug)]
pub struct PaintWindow {
    pub viewport: ViewportLayout,
    pub range: PageRange,
    pub bytes: usize,
    pub shaped_fragments: usize,
    pub resumed_at_page: usize,
}

#[must_use]
pub fn window_of(
    document: &Document,
    shaper: &dyn LineShaper,
    measures: &DocumentMeasures,
    visible: PageRange,
    policy: WindowPolicy,
) -> PaintWindow {
    let total = measures.pages.len();
    let visible = PageRange::new(visible.start.min(total), visible.end.min(total));
    let wanted = policy.window_for(visible, total);
    if wanted.start >= wanted.end {
        return PaintWindow {
            viewport: ViewportLayout {
                total_pages: total,
                pages: Vec::new(),
            },
            range: wanted,
            bytes: 0,
            shaped_fragments: 0,
            resumed_at_page: 0,
        };
    }

    let checkpoint = checkpoint_at_or_before(measures, wanted.start);
    let need_from = checkpoint
        .table_headers
        .iter()
        .copied()
        .fold(checkpoint.at.fragment, u32::min) as usize;
    let need_to = (measures.pages[wanted.end - 1].flow.end.fragment as usize + 1)
        .min(measures.fragment_count);

    let blocks = blocks_with_endnotes(document, document.body(), &measures.endnotes);
    let from_block = match measures.resume {
        FlowResume::AnyBlock => measures
            .block_starts
            .partition_point(|start| (*start as usize) <= need_from)
            .saturating_sub(1),
        FlowResume::FromStart => 0,
    };
    let (galley, base) = flow_body_range(
        document,
        shaper,
        &blocks,
        measures.content_width,
        from_block,
        need_from..need_to,
        &measures.block_starts,
        NoteFlow::with_labels(&measures.labels),
        single_section_line_grid(document),
        &FoldSet::EMPTY,
        crate::docs::layout::flow::MeasureFit::Bleed,
        MeasureResume::default(),
    );
    let shaped_fragments = galley.len();

    let paginated = paginate_from_based(&galley, base, &measures.config, checkpoint);
    let first = checkpoint.page_index as usize;
    let mut pages: Vec<Page> = paginated.pages;
    let take_from = wanted.start.saturating_sub(first);
    let take_to = (wanted.end - first).min(pages.len());
    let pages = if take_from < take_to {
        pages.drain(take_from..take_to).collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let pages = finish_window_pages(document, shaper, measures, wanted.start, pages);

    let costs: Vec<usize> = pages.iter().map(page_paint_bytes).collect();
    let visible_lo = visible.start.max(wanted.start);
    let visible_hi = visible.end.min(wanted.end).max(visible_lo);
    let mut lo = visible_lo - wanted.start;
    let mut hi = (visible_hi - wanted.start).max(lo);
    let mut bytes: usize = costs[lo..hi].iter().sum();
    loop {
        let grew_after = hi < pages.len() && bytes + costs[hi] <= policy.budget_bytes;
        if grew_after {
            bytes += costs[hi];
            hi += 1;
        }
        let grew_before = lo > 0 && bytes + costs[lo - 1] <= policy.budget_bytes;
        if grew_before {
            lo -= 1;
            bytes += costs[lo];
        }
        if !grew_after && !grew_before {
            break;
        }
    }

    let page_height = i64::from(measures.config.page_size.height.raw());
    let first_index = wanted.start + lo;
    let visible_pages: Vec<VisiblePage> = pages
        .into_iter()
        .enumerate()
        .filter(|(offset, _)| *offset >= lo && *offset < hi)
        .map(|(offset, page)| VisiblePage {
            y_offset: stacked_offset(page_height, wanted.start + offset),
            page,
        })
        .collect();
    let built = PageRange::new(first_index, first_index + visible_pages.len());

    PaintWindow {
        viewport: ViewportLayout {
            total_pages: total,
            pages: visible_pages,
        },
        range: built,
        bytes,
        shaped_fragments,
        resumed_at_page: checkpoint.page_index as usize,
    }
}

fn finish_window_pages(
    document: &Document,
    shaper: &dyn LineShaper,
    measures: &DocumentMeasures,
    first_index: usize,
    pages: Vec<Page>,
) -> Vec<Page> {
    if pages.is_empty() {
        return pages;
    }
    let sections = &document.definitions().sections;
    let section = sections.first();
    let plan = &measures.plan;
    let mirror = document.definitions().settings.mirror_margins;
    let palette = document
        .definitions()
        .color_scheme
        .as_ref()
        .map(crate::docs::layout::flow::resolve_palette);
    let mut layout = crate::docs::layout::page::PaginatedLayout { pages };
    apply_page_vertical_alignment(&mut layout, sections);
    for page in &mut layout.pages {
        let section_page_number = page.number;
        let config = mirrored_page_config(&plan.config, mirror, page.number);
        place_running_content_on_page(page, &plan.running, &config, section_page_number);
        page.page_borders = resolve_page_borders(
            &plan.page_borders,
            section_page_number,
            page.page_size,
            page.content_area,
            palette.as_ref(),
        );
    }
    let labels: Vec<String> = (0..layout.pages.len())
        .map(|offset| page_number_label_at(section, first_index + offset))
        .collect();
    resolve_fields_labeled_with_total(
        &mut layout,
        &labels,
        &measures.pages.len().to_string(),
        shaper,
    );
    layout.pages
}

fn checkpoint_at_or_before(measures: &DocumentMeasures, index: usize) -> &Checkpoint {
    static START: std::sync::OnceLock<Checkpoint> = std::sync::OnceLock::new();
    let slot = measures
        .checkpoints
        .partition_point(|c| (c.page_index as usize) <= index);
    match slot
        .checked_sub(1)
        .and_then(|i| measures.checkpoints.get(i))
    {
        Some(checkpoint) => checkpoint,
        None => START.get_or_init(|| Checkpoint {
            page_index: 0,
            at: crate::docs::layout::page::FlowPos::at(0),
            current_table: None,
            table_headers: Vec::new(),
        }),
    }
}

fn stacked_offset(page_height: i64, index: usize) -> Twip {
    let raw = page_height.saturating_mul(index as i64);
    Twip(raw.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

#[must_use]
pub fn page_paint_bytes(page: &Page) -> usize {
    let placed = |list: &[crate::docs::layout::page::PlacedFragment]| -> usize {
        size_of_val(list) + list.iter().map(|p| p.fragment.paint_bytes()).sum::<usize>()
    };
    size_of::<Page>() + placed(&page.placed) + placed(&page.header) + placed(&page.footer)
}
