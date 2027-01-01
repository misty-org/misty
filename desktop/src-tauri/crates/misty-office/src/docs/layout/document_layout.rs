use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, Document, HeaderFooterKind, HeaderFooterRef, NoteId, NoteKind, NotePosition,
    PageBorders, PageVerticalAlignment, SectionBoundary,
};

use crate::docs::layout::anchor::{
    body_wrap_rects, header_float_reserve_for_section, place_floats,
};
use crate::docs::layout::block::BreakControl;
use crate::docs::layout::block::{BlockFragment, CellFragment, CellVerticalMerge};
use crate::docs::layout::columns::{
    ColumnLayout, SectionRun, column_layout, paginate_columns, section_start_parity,
    section_starts_new_page,
};
use crate::docs::layout::flow::MeasureFit;
use crate::docs::layout::flow::{
    NoteFlow, ParagraphFloatExclusion, ParagraphFloatExclusions, ReviewView,
    build_galley_cached_labeled, build_galley_for_blocks_inner, flow_header_footer_labeled,
    line_grid_for_section,
};
use crate::docs::layout::fold::FoldSet;
use crate::docs::layout::incremental::{DirtySet, GalleyCache};
use crate::docs::layout::note_numbering::{
    NoteLabels, note_props_for_section, resolve_note_labels, visit_block_note_refs,
};
use crate::docs::layout::notes::{paginate_section_footnotes, run_has_body_footnotes};
use crate::docs::layout::paginate::{
    PageConfig, page_number_labels, resolve_anchored_fields_labeled, resolve_fields_labeled,
};
use crate::docs::layout::running::{HeaderFooter, RunningContent, place_running_content_on_page};
use crate::docs::layout::units::{Point, Rect, Size, Twip, emu_to_twip_extent};
use crate::docs::layout::wrap_contour::{contour_exclusions, contour_span};
use crate::docs::layout::wrap_side::band_exclusion;
use crate::docs::model::v1::SectionId;

const LETTER: Size = Size {
    width: Twip(12_240),
    height: Twip(15_840),
};
const ONE_INCH: Twip = Twip(1_440);
const DEFAULT_BAND_DISTANCE: Twip = Twip(720);

pub const DEFAULT_TILE_HEIGHT: Twip = Twip(15_840);

const MIN_REFLOW_COLUMN: Twip = Twip(1_440);
const MAX_REFLOW_COLUMN: Twip = Twip(31_680);
const MIN_TILE_HEIGHT: Twip = Twip(2_880);
const MAX_TILE_HEIGHT: Twip = Twip(47_520);

const REFLOW_FIELD_REFUSAL: &str = "—";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LayoutView {
    #[default]
    Paged,
    Reflow {
        content_width: Twip,
        tile_height: Twip,
        gutter: Twip,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ReflowRefused {
    ColumnTooNarrow(Twip),
    ColumnTooWide(Twip),
    TileTooShort(Twip),
    TileTooTall(Twip),
    GutterOutOfRange(Twip),
}

impl ReflowRefused {
    #[must_use]
    pub fn reason(self) -> String {
        match self {
            Self::ColumnTooNarrow(w) => format!(
                "a reflow column of {} twips is narrower than the {} twip (1in) minimum, which is \
                 the narrowest measure text still breaks into lines at",
                w.raw(),
                MIN_REFLOW_COLUMN.raw()
            ),
            Self::ColumnTooWide(w) => format!(
                "a reflow column of {} twips is wider than the {} twip (22in) maximum, which is \
                 wider than any paper this engine lays out",
                w.raw(),
                MAX_REFLOW_COLUMN.raw()
            ),
            Self::TileTooShort(h) => format!(
                "a reflow tile of {} twips is shorter than the {} twip (2in) minimum; a shorter \
                 tile multiplies the number of rasters for no reader benefit",
                h.raw(),
                MIN_TILE_HEIGHT.raw()
            ),
            Self::TileTooTall(h) => format!(
                "a reflow tile of {} twips is taller than the {} twip (33in) maximum, which is the \
                 tallest raster a browser canvas accepts",
                h.raw(),
                MAX_TILE_HEIGHT.raw()
            ),
            Self::GutterOutOfRange(g) => format!(
                "a reflow gutter of {} twips is out of range; it must be zero or more and no wider \
                 than the column it pads",
                g.raw()
            ),
        }
    }
}

impl core::fmt::Display for ReflowRefused {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.reason())
    }
}

impl std::error::Error for ReflowRefused {}

impl LayoutView {
    pub fn reflow(
        content_width: Twip,
        tile_height: Twip,
        gutter: Twip,
    ) -> Result<Self, ReflowRefused> {
        if content_width < MIN_REFLOW_COLUMN {
            return Err(ReflowRefused::ColumnTooNarrow(content_width));
        }
        if content_width > MAX_REFLOW_COLUMN {
            return Err(ReflowRefused::ColumnTooWide(content_width));
        }
        if tile_height < MIN_TILE_HEIGHT {
            return Err(ReflowRefused::TileTooShort(tile_height));
        }
        if tile_height > MAX_TILE_HEIGHT {
            return Err(ReflowRefused::TileTooTall(tile_height));
        }
        if gutter < Twip::ZERO || gutter > content_width {
            return Err(ReflowRefused::GutterOutOfRange(gutter));
        }
        Ok(Self::Reflow {
            content_width,
            tile_height,
            gutter,
        })
    }

    #[must_use]
    pub const fn is_reflow(self) -> bool {
        matches!(self, Self::Reflow { .. })
    }

    #[must_use]
    pub const fn measure_fit(self) -> MeasureFit {
        if self.is_reflow() {
            MeasureFit::Scroll
        } else {
            MeasureFit::Bleed
        }
    }

    #[must_use]
    pub fn approximations(self, document: &Document) -> Vec<String> {
        let LayoutView::Reflow { content_width, .. } = self else {
            return Vec::new();
        };
        let found = crate::docs::layout::reflow_report::survey(document, content_width);
        let mut out = Vec::new();
        if found.scrolled_table {
            out.push(
                "A table wider than the reading column keeps the column widths the document \
                 declares and scrolls sideways inside the column — drag its scrollbar, scroll \
                 sideways over it, or move the caret through it. Nothing is narrowed or hidden."
                    .to_owned(),
            );
        }
        if found.over_wide_content {
            out.push(
                "An image wider than the reading column, or a table wider than the table cell it \
                 sits in, has been fitted to it — an image is scaled down with its proportions \
                 kept, and a nested table's columns are narrowed from the widths the document \
                 declares. Nothing is hidden, but the widths are not the author's; switch to \
                 page view to see them."
                    .to_owned(),
            );
        }
        if found.page_anchored_drawing {
            out.push(
                "A drawing anchored to the page or to the margin keeps its paper-relative \
                 position, because a reflow tile has no page edges for it to be relative to; it \
                 can therefore sit away from the text it belongs with."
                    .to_owned(),
            );
        }
        if found.note {
            out.push(
                "A footnote is placed at the bottom of the tile its reference lands in, which is \
                 a raster boundary rather than a page bottom, so it can fall mid-thought rather \
                 than under the page that cites it."
                    .to_owned(),
            );
        }
        if found.page_field {
            out.push(
                "A PAGE or NUMPAGES field prints a refusal token rather than a number, because a \
                 tile index is not a page number."
                    .to_owned(),
            );
        }
        out
    }
}

#[must_use]
fn reflow_page_config(section: SectionId, view: LayoutView) -> Option<PageConfig> {
    let LayoutView::Reflow {
        content_width,
        tile_height,
        gutter,
    } = view
    else {
        return None;
    };
    Some(PageConfig {
        section,
        page_size: Size::new(content_width + gutter + gutter, tile_height),
        margin_top: Twip::ZERO,
        margin_bottom: Twip::ZERO,
        margin_start: gutter,
        margin_end: gutter,
        header_distance: Twip::ZERO,
        footer_distance: Twip::ZERO,
        header_height: Twip::ZERO,
        footer_height: Twip::ZERO,
    })
}

fn suspend_page_break_constraints(galley: &mut [BlockFragment]) {
    for fragment in galley {
        suspend_breaks_in_fragment(fragment);
    }
}

fn suspend_breaks_in_fragment(fragment: &mut BlockFragment) {
    match fragment {
        BlockFragment::Paragraph {
            lines,
            break_control,
            ..
        } => {
            *break_control = BreakControl::default();
            for line in &mut lines.lines {
                line.page_break_after = false;
                for text_box in &mut line.text_boxes {
                    for block in &mut text_box.blocks {
                        suspend_breaks_in_fragment(block);
                    }
                }
            }
        }
        BlockFragment::TableRow { cells, header, .. } => {
            *header = false;
            for cell in cells {
                for block in &mut cell.blocks {
                    suspend_breaks_in_fragment(block);
                }
            }
        }
    }
}

fn trim_reflow_tiles(layout: &mut crate::docs::layout::page::PaginatedLayout) {
    for page in &mut layout.pages {
        let flowed = page
            .placed
            .iter()
            .chain(page.footnotes.iter())
            .map(|placed| placed.rect.bottom());
        let floats = page.anchored.iter().map(|anchor| anchor.rect.bottom());
        let Some(extent) = flowed.chain(floats).max() else {
            continue;
        };
        if extent <= page.content_area.origin.y || extent >= page.page_size.height {
            continue;
        }
        page.page_size.height = extent;
        page.content_area.size.height = extent - page.content_area.origin.y;
    }
}

#[must_use]
pub fn document_page_config(document: &Document) -> PageConfig {
    let sections = &document.definitions().sections;
    match sections.first() {
        Some(section) => section_page_config(section),
        None => PageConfig {
            section: SectionId::new(document.id()),
            page_size: LETTER,
            margin_top: ONE_INCH,
            margin_bottom: ONE_INCH,
            margin_start: ONE_INCH,
            margin_end: ONE_INCH,
            header_distance: DEFAULT_BAND_DISTANCE,
            footer_distance: DEFAULT_BAND_DISTANCE,
            header_height: Twip::ZERO,
            footer_height: Twip::ZERO,
        },
    }
}

fn section_page_config(section: &SectionBoundary) -> PageConfig {
    let gutter = Twip(section.page_margins.gutter_twips.unwrap_or(0).max(0));
    PageConfig {
        section: section.id,
        page_size: Size::new(
            Twip(section.page_size.width_twips),
            Twip(section.page_size.height_twips),
        ),
        margin_top: Twip(section.page_margins.top_twips),
        margin_bottom: Twip(section.page_margins.bottom_twips),
        margin_start: Twip(section.page_margins.start_twips) + gutter,
        margin_end: Twip(section.page_margins.end_twips),
        header_distance: section
            .page_margins
            .header_twips
            .map_or(DEFAULT_BAND_DISTANCE, Twip),
        footer_distance: section
            .page_margins
            .footer_twips
            .map_or(DEFAULT_BAND_DISTANCE, Twip),
        header_height: Twip::ZERO,
        footer_height: Twip::ZERO,
    }
}

fn build_running_content(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    section: &SectionBoundary,
    content_width: Twip,
    labels: &NoteLabels,
) -> RunningContent {
    let defs = document.definitions();
    let mut header = HeaderFooter::default();
    let mut footer = HeaderFooter::default();

    for reference in &section.headers {
        if let Some(hf) = defs.headers.get(&reference.reference) {
            let flowed =
                flow_header_footer_labeled(document, &hf.blocks, shaper, content_width, labels);
            *variant_mut(&mut header, reference.kind) = flowed;
        }
    }
    for reference in &section.footers {
        if let Some(hf) = defs.footers.get(&reference.reference) {
            let flowed =
                flow_header_footer_labeled(document, &hf.blocks, shaper, content_width, labels);
            *variant_mut(&mut footer, reference.kind) = flowed;
        }
    }

    RunningContent {
        header,
        footer,
        title_page: section.title_page.unwrap_or(false),
        even_and_odd: defs.settings.even_and_odd_headers,
    }
}

fn variant_mut(
    hf: &mut HeaderFooter,
    kind: HeaderFooterKind,
) -> &mut Vec<crate::docs::layout::block::BlockFragment> {
    match kind {
        HeaderFooterKind::Default => &mut hf.default,
        HeaderFooterKind::First => &mut hf.first,
        HeaderFooterKind::Even => &mut hf.even,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SectionPlan {
    pub(crate) config: PageConfig,
    pub(crate) running: RunningContent,
    pub(crate) page_borders: PageBorders,
}

pub(crate) fn build_section_plans(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    labels: &NoteLabels,
    view: LayoutView,
) -> Vec<SectionPlan> {
    let mut plans = Vec::new();
    let mut effective_headers: Vec<HeaderFooterRef> = Vec::new();
    let mut effective_footers: Vec<HeaderFooterRef> = Vec::new();

    for section in &document.definitions().sections {
        if let Some(config) = reflow_page_config(section.id, view) {
            plans.push(SectionPlan {
                config,
                running: RunningContent::default(),
                page_borders: PageBorders::default(),
            });
            continue;
        }
        merge_running_refs(&mut effective_headers, &section.headers);
        merge_running_refs(&mut effective_footers, &section.footers);

        let mut effective_section = section.clone();
        effective_section.headers.clone_from(&effective_headers);
        effective_section.footers.clone_from(&effective_footers);

        let mut config = section_page_config(section);
        let content_width = config.content_area().size.width;
        let running =
            build_running_content(document, shaper, &effective_section, content_width, labels);
        let (header_height, footer_height) = running.band_heights();
        let header_float =
            header_float_reserve_for_section(document, shaper, &config, &effective_section);
        config.header_height = header_height.max(header_float);
        config.footer_height = footer_height;
        plans.push(SectionPlan {
            config,
            running,
            page_borders: section.page_borders.clone(),
        });
    }

    if plans.is_empty() {
        let fallback = document_page_config(document);
        match reflow_page_config(fallback.section, view) {
            Some(config) => plans.push(SectionPlan {
                config,
                running: RunningContent::default(),
                page_borders: PageBorders::default(),
            }),
            None => plans.push(SectionPlan {
                config: fallback,
                running: RunningContent {
                    even_and_odd: document.definitions().settings.even_and_odd_headers,
                    ..RunningContent::default()
                },
                page_borders: PageBorders::default(),
            }),
        }
    }
    plans
}

fn merge_running_refs(effective: &mut Vec<HeaderFooterRef>, current: &[HeaderFooterRef]) {
    for reference in current {
        if let Some(slot) = effective
            .iter_mut()
            .find(|existing| existing.kind == reference.kind)
        {
            *slot = *reference;
        } else {
            effective.push(*reference);
        }
    }
}

fn build_section_runs(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    plans: &[SectionPlan],
    review_view: ReviewView,
    labels: &NoteLabels,
    view: LayoutView,
    folds: &FoldSet,
) -> Vec<SectionRun> {
    build_section_runs_inner(
        document,
        shaper,
        plans,
        None,
        review_view,
        labels,
        view,
        folds,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_section_runs_with_exclusions(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    plans: &[SectionPlan],
    exclusions: &ParagraphFloatExclusions,
    review_view: ReviewView,
    labels: &NoteLabels,
    view: LayoutView,
    folds: &FoldSet,
) -> Vec<SectionRun> {
    build_section_runs_inner(
        document,
        shaper,
        plans,
        Some(exclusions),
        review_view,
        labels,
        view,
        folds,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_section_runs_inner(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    plans: &[SectionPlan],
    exclusions: Option<&ParagraphFloatExclusions>,
    review_view: ReviewView,
    labels: &NoteLabels,
    view: LayoutView,
    folds: &FoldSet,
) -> Vec<SectionRun> {
    let sections = &document.definitions().sections;
    let body = document.body();
    if sections.is_empty() {
        let config = plans[0].config;
        let content = config.content_area();
        let layout = ColumnLayout::single(content);
        let blocks = blocks_with_endnotes(document, body, &referenced_endnotes(body));
        let mut galley = build_body_galley(
            document,
            shaper,
            &blocks,
            layout.flow_width(),
            exclusions,
            review_view,
            None,
            labels,
            folds,
            view.measure_fit(),
        );
        if view.is_reflow() {
            suspend_page_break_constraints(&mut galley);
        }
        return vec![SectionRun {
            config,
            layout,
            galley,
            column_galleys: Vec::new(),
            starts_new_page: true,
            start_parity: None,
            mirror_margins: !view.is_reflow() && document.definitions().settings.mirror_margins,
        }];
    }

    let mut runs = Vec::new();
    let mut start = 0usize;
    let mut emitted: Vec<NoteId> = Vec::new();
    for (end_excl, boundary) in section_break_points(body, sections) {
        let slice = &body[start..end_excl];
        let section_endnotes = if section_ends_endnotes(document, boundary) {
            take_unemitted(&referenced_endnotes(slice), &mut emitted)
        } else {
            Vec::new()
        };
        push_section_run(
            document,
            shaper,
            plan_for_section(plans, boundary.id),
            boundary,
            &blocks_with_endnotes(document, slice, &section_endnotes),
            exclusions,
            review_view,
            labels,
            view,
            folds,
            &mut runs,
        );
        start = end_excl;
    }
    if let Some(last) = sections.last() {
        let remaining = take_unemitted(&referenced_endnotes(body), &mut emitted);
        push_section_run(
            document,
            shaper,
            plan_for_section(plans, last.id),
            last,
            &blocks_with_endnotes(document, &body[start..], &remaining),
            exclusions,
            review_view,
            labels,
            view,
            folds,
            &mut runs,
        );
    }
    runs
}

fn section_ends_endnotes(document: &Document, section: &SectionBoundary) -> bool {
    note_props_for_section(document, Some(section), NoteKind::Endnote).position
        == NotePosition::SectionEnd
}

fn take_unemitted(wanted: &[NoteId], emitted: &mut Vec<NoteId>) -> Vec<NoteId> {
    let mut out = Vec::new();
    for id in wanted {
        if !emitted.contains(id) {
            emitted.push(*id);
            out.push(*id);
        }
    }
    out
}

pub(crate) fn blocks_with_endnotes<'a>(
    document: &Document,
    blocks: &'a [BlockNode],
    endnotes: &[NoteId],
) -> Cow<'a, [BlockNode]> {
    if endnotes.is_empty() {
        return Cow::Borrowed(blocks);
    }
    let mut out = blocks.to_vec();
    for id in endnotes {
        if let Some(note) = document.definitions().endnotes.get(id) {
            out.extend(note.blocks.clone());
        }
    }
    Cow::Owned(out)
}

pub(crate) fn referenced_endnotes(blocks: &[BlockNode]) -> Vec<NoteId> {
    let mut out = Vec::new();
    for block in blocks {
        visit_block_note_refs(block, &mut |kind, note| {
            if kind == NoteKind::Endnote {
                push_unique_endnote(&mut out, note);
            }
        });
    }
    out
}

fn push_unique_endnote(out: &mut Vec<NoteId>, note: NoteId) {
    if !out.contains(&note) {
        out.push(note);
    }
}

fn plan_for_section(plans: &[SectionPlan], section: SectionId) -> &SectionPlan {
    plans
        .iter()
        .find(|plan| plan.config.section == section)
        .unwrap_or(&plans[0])
}

fn section_break_points<'a>(
    body: &[BlockNode],
    sections: &'a [SectionBoundary],
) -> Vec<(usize, &'a SectionBoundary)> {
    let mut points = Vec::new();
    for (i, block) in body.iter().enumerate() {
        if let BlockNode::Paragraph(paragraph) = block
            && let Some(sid) = paragraph.properties.section_break
        {
            let boundary = sections
                .iter()
                .find(|s| s.id == sid)
                .or_else(|| sections.first());
            if let Some(boundary) = boundary {
                points.push((i + 1, boundary));
            }
        }
    }
    points
}

#[allow(clippy::too_many_arguments)]
fn push_section_run(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    plan: &SectionPlan,
    boundary: &SectionBoundary,
    blocks: &[BlockNode],
    exclusions: Option<&ParagraphFloatExclusions>,
    review_view: ReviewView,
    labels: &NoteLabels,
    view: LayoutView,
    folds: &FoldSet,
    runs: &mut Vec<SectionRun>,
) {
    if blocks.is_empty() {
        return;
    }
    let config = plan.config;

    let layout = if view.is_reflow() {
        ColumnLayout::single(config.content_area())
    } else {
        column_layout(&boundary.columns, config.content_area())
    };
    let mut galley = build_body_galley(
        document,
        shaper,
        blocks,
        layout.flow_width(),
        exclusions,
        review_view,
        line_grid_for_section(
            boundary,
            document.definitions().settings.adjust_line_height_in_table,
        ),
        labels,
        folds,
        view.measure_fit(),
    );
    if view.is_reflow() {
        suspend_page_break_constraints(&mut galley);
    }
    let column_galleys = if layout.has_unequal_widths() {
        layout
            .flow_widths()
            .into_iter()
            .map(|width| {
                build_body_galley(
                    document,
                    shaper,
                    blocks,
                    width,
                    exclusions,
                    review_view,
                    line_grid_for_section(
                        boundary,
                        document.definitions().settings.adjust_line_height_in_table,
                    ),
                    labels,
                    folds,
                    view.measure_fit(),
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    runs.push(SectionRun {
        config,
        layout,
        galley,
        column_galleys,
        starts_new_page: !view.is_reflow() && section_starts_new_page(boundary),
        start_parity: if view.is_reflow() {
            None
        } else {
            section_start_parity(boundary)
        },
        mirror_margins: !view.is_reflow() && document.definitions().settings.mirror_margins,
    });
}

#[allow(clippy::too_many_arguments)]
fn build_body_galley(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    blocks: &[BlockNode],
    width: Twip,
    exclusions: Option<&ParagraphFloatExclusions>,
    review_view: ReviewView,
    line_grid: Option<crate::docs::layout::flow::LineGrid>,
    labels: &NoteLabels,
    folds: &FoldSet,
    fit: MeasureFit,
) -> Vec<BlockFragment> {
    let mut galley = build_galley_for_blocks_inner(
        document,
        shaper,
        blocks,
        width,
        exclusions,
        review_view,
        NoteFlow {
            label: None,
            labels: Some(labels),
        },
        line_grid,
        folds,
        fit,
    );
    crate::docs::layout::table_float::lift_floating_rows(&mut galley, document);
    galley
}

#[must_use]
pub fn paginate_document(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
) -> crate::docs::layout::page::PaginatedLayout {
    paginate_document_view(document, shaper, ReviewView::Editing)
}

#[must_use]
pub fn paginate_document_view(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    review_view: ReviewView,
) -> crate::docs::layout::page::PaginatedLayout {
    paginate_document_in(document, shaper, review_view, LayoutView::Paged)
}

#[must_use]
pub fn paginate_document_in(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    review_view: ReviewView,
    view: LayoutView,
) -> crate::docs::layout::page::PaginatedLayout {
    paginate_document_folded(document, shaper, review_view, view, &FoldSet::EMPTY)
}

#[must_use]
pub fn paginate_document_folded(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    review_view: ReviewView,
    view: LayoutView,
    folds: &FoldSet,
) -> crate::docs::layout::page::PaginatedLayout {
    let mut labels = resolve_note_labels(document, None);
    let mut layout = paginate_with_note_labels(document, shaper, review_view, &labels, view, folds);
    if !labels.restarts_each_page() {
        return layout;
    }
    for _ in 0..NOTE_PAGE_RESTART_PASSES {
        let next = resolve_note_labels(document, Some(&layout));
        if next == labels {
            return layout;
        }
        labels = next;
        layout = paginate_with_note_labels(document, shaper, review_view, &labels, view, folds);
    }
    layout
}

const NOTE_PAGE_RESTART_PASSES: usize = 3;

fn paginate_with_note_labels(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    review_view: ReviewView,
    labels: &NoteLabels,
    view: LayoutView,
    folds: &FoldSet,
) -> crate::docs::layout::page::PaginatedLayout {
    let plans = build_section_plans(document, shaper, labels, view);
    let runs = build_section_runs(document, shaper, &plans, review_view, labels, view, folds);
    finish_pagination(
        document,
        shaper,
        &plans,
        &runs,
        review_view,
        labels,
        view,
        folds,
    )
}

#[must_use]
pub fn paginate_document_cached(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    cache: &mut GalleyCache,
    dirty: &DirtySet,
) -> crate::docs::layout::page::PaginatedLayout {
    paginate_document_view_cached(document, shaper, cache, dirty, ReviewView::Editing)
}

#[must_use]
pub fn paginate_document_view_cached(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    cache: &mut GalleyCache,
    dirty: &DirtySet,
    review_view: ReviewView,
) -> crate::docs::layout::page::PaginatedLayout {
    paginate_document_view_after_edit(document, shaper, cache, dirty, review_view, None).layout
}

#[derive(Debug)]
pub struct LayoutUpdate {
    pub layout: crate::docs::layout::page::PaginatedLayout,
    pub previous: Option<crate::docs::layout::page::PaginatedLayout>,
    pub changed_pages: Option<std::ops::Range<usize>>,
}

#[must_use]
pub fn paginate_document_view_after_edit(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    cache: &mut GalleyCache,
    dirty: &DirtySet,
    review_view: ReviewView,
    previous: Option<crate::docs::layout::page::PaginatedLayout>,
) -> LayoutUpdate {
    paginate_document_after_edit_in(
        document,
        shaper,
        cache,
        dirty,
        review_view,
        previous,
        LayoutView::Paged,
    )
}

#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn paginate_document_after_edit_in(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    cache: &mut GalleyCache,
    dirty: &DirtySet,
    review_view: ReviewView,
    previous: Option<crate::docs::layout::page::PaginatedLayout>,
    view: LayoutView,
) -> LayoutUpdate {
    paginate_document_after_edit_folded(
        document,
        shaper,
        cache,
        dirty,
        review_view,
        previous,
        view,
        &FoldSet::EMPTY,
    )
}

#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn paginate_document_after_edit_folded(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    cache: &mut GalleyCache,
    dirty: &DirtySet,
    review_view: ReviewView,
    previous: Option<crate::docs::layout::page::PaginatedLayout>,
    view: LayoutView,
    folds: &FoldSet,
) -> LayoutUpdate {
    let labels = resolve_note_labels(document, None);
    if labels.restarts_each_page() {
        cache.discard_retention();
        return LayoutUpdate {
            layout: paginate_document_folded(document, shaper, review_view, view, folds),
            previous,
            changed_pages: None,
        };
    }
    let plans = build_section_plans(document, shaper, &labels, view);
    let mut runs = build_section_runs_cached(
        document,
        shaper,
        &plans,
        cache,
        dirty,
        &labels,
        review_view,
        view,
        folds,
    );
    let resumed = match previous {
        Some(previous) => resume_pagination(document, shaper, &plans, &runs, cache, previous, view),
        None => Resume::NotOffered,
    };
    let (layout, returned, changed_pages) = match resumed {
        Resume::Resumed {
            layout,
            reflowed,
            changed_pages,
        } => {
            cache.note_reflowed_pages(reflowed, true);
            (layout, None, Some(changed_pages))
        }
        Resume::Refused(previous) => {
            let layout = finish_pagination(
                document,
                shaper,
                &plans,
                &runs,
                review_view,
                &labels,
                view,
                folds,
            );
            cache.note_reflowed_pages(layout.pages.len(), false);
            (layout, Some(previous), None)
        }
        Resume::NotOffered => {
            let layout = finish_pagination(
                document,
                shaper,
                &plans,
                &runs,
                review_view,
                &labels,
                view,
                folds,
            );
            cache.note_reflowed_pages(layout.pages.len(), false);
            (layout, None, None)
        }
    };
    if let [run] = runs.as_mut_slice() {
        cache.retain_galley(std::mem::take(&mut run.galley), labels.fingerprint());
    } else {
        cache.discard_retention();
    }
    LayoutUpdate {
        layout,
        previous: returned,
        changed_pages,
    }
}

enum Resume {
    Resumed {
        layout: crate::docs::layout::page::PaginatedLayout,
        reflowed: usize,
        changed_pages: std::ops::Range<usize>,
    },
    Refused(crate::docs::layout::page::PaginatedLayout),
    NotOffered,
}

#[allow(clippy::too_many_arguments)]
fn resume_pagination(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    plans: &[SectionPlan],
    runs: &[SectionRun],
    cache: &GalleyCache,
    previous: crate::docs::layout::page::PaginatedLayout,
    view: LayoutView,
) -> Resume {
    let [run] = runs else {
        return Resume::Refused(previous);
    };
    let Some((first_dirty, dirty_end, previous_galley_len)) = cache.rebuilt_span_last_build()
    else {
        return Resume::Refused(previous);
    };
    if !run.column_galleys.is_empty()
        || run.mirror_margins
        || run_has_body_footnotes(run)
        || previous.pages.is_empty()
        || dirty_end > run.galley.len()
    {
        return Resume::Refused(previous);
    }
    if document.definitions().sections.iter().any(|section| {
        !matches!(
            section.vertical_alignment,
            None | Some(PageVerticalAlignment::Top)
        )
    }) {
        return Resume::Refused(previous);
    }
    let previous_page_count = previous.pages.len();
    let suffix = (run.galley.len() - dirty_end) as u32;
    let (mut layout, stats) = crate::docs::layout::paginate::repaginate_at(
        previous,
        previous_galley_len,
        &run.galley,
        first_dirty,
        suffix,
        &run.config,
    );
    for page in &mut layout.pages {
        page.clear_post_pagination();
    }
    post_pagination_passes(document, shaper, plans, &mut layout, view);
    if !paragraph_float_exclusions(
        document,
        shaper,
        plans,
        &layout,
        view.measure_fit().without_scroll(),
    )
    .is_empty()
    {
        return Resume::NotOffered;
    }
    let changed_pages = if layout.pages.len() == previous_page_count {
        stats.reused_prefix..stats.reused_prefix + stats.reflowed
    } else {
        0..layout.pages.len().max(previous_page_count)
    };
    Resume::Resumed {
        layout,
        reflowed: stats.reflowed,
        changed_pages,
    }
}

#[allow(clippy::too_many_arguments)]
fn finish_pagination(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    plans: &[SectionPlan],
    runs: &[SectionRun],
    review_view: ReviewView,
    labels: &NoteLabels,
    view: LayoutView,
    folds: &FoldSet,
) -> crate::docs::layout::page::PaginatedLayout {
    let mut layout = finish_pagination_pass(document, shaper, plans, runs, labels, view);
    let mut exclusions = paragraph_float_exclusions(
        document,
        shaper,
        plans,
        &layout,
        view.measure_fit().without_scroll(),
    );
    if exclusions.is_empty() {
        return layout;
    }

    let mut previous_exclusions = exclusions.clone();
    for _ in 0..3 {
        let applied_exclusions = exclusions.clone();
        let runs = build_section_runs_with_exclusions(
            document,
            shaper,
            plans,
            &exclusions,
            review_view,
            labels,
            view,
            folds,
        );
        let next = finish_pagination_pass(document, shaper, plans, &runs, labels, view);
        let next_exclusions = paragraph_float_exclusions(
            document,
            shaper,
            plans,
            &next,
            view.measure_fit().without_scroll(),
        );
        if next_exclusions == exclusions {
            return next;
        }
        layout = next;
        previous_exclusions = applied_exclusions;
        exclusions = next_exclusions;
        if exclusions.is_empty() {
            return layout;
        }
    }

    let conservative = conservative_exclusions(&previous_exclusions, &exclusions);
    let runs = build_section_runs_with_exclusions(
        document,
        shaper,
        plans,
        &conservative,
        review_view,
        labels,
        view,
        folds,
    );
    finish_pagination_pass(document, shaper, plans, &runs, labels, view)
}

fn finish_pagination_pass(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    plans: &[SectionPlan],
    runs: &[SectionRun],
    labels: &NoteLabels,
    view: LayoutView,
) -> crate::docs::layout::page::PaginatedLayout {
    let mut layout = if runs.iter().any(run_has_body_footnotes) {
        paginate_section_footnotes(
            document,
            shaper,
            runs,
            labels,
            view.measure_fit().without_scroll(),
        )
    } else {
        paginate_columns(runs)
    };
    post_pagination_passes(document, shaper, plans, &mut layout, view);
    layout
}

fn post_pagination_passes(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    plans: &[SectionPlan],
    layout: &mut crate::docs::layout::page::PaginatedLayout,
    view: LayoutView,
) {
    let fallback_config = plans[0].config;
    if !view.is_reflow() {
        apply_page_vertical_alignment(layout, &document.definitions().sections);
    }

    let mirror_margins = document.definitions().settings.mirror_margins;
    let palette = document
        .definitions()
        .color_scheme
        .as_ref()
        .map(crate::docs::layout::flow::resolve_palette);
    let mut section_page_numbers: BTreeMap<SectionId, u32> = BTreeMap::new();
    for page in &mut layout.pages {
        let section_page_number = section_page_numbers.entry(page.section).or_default();
        *section_page_number = section_page_number.saturating_add(1);
        let plan = plan_for_section(plans, page.section);
        let config = mirrored_page_config(&plan.config, mirror_margins, page.number);
        place_running_content_on_page(page, &plan.running, &config, *section_page_number);
        page.page_borders = crate::docs::layout::page_border::resolve_page_borders(
            &plan.page_borders,
            *section_page_number,
            page.page_size,
            page.content_area,
            palette.as_ref(),
        );
    }
    let (page_labels, total_label) = if view.is_reflow() {
        (
            vec![REFLOW_FIELD_REFUSAL.to_owned(); layout.pages.len()],
            REFLOW_FIELD_REFUSAL.to_owned(),
        )
    } else {
        (
            page_number_labels(layout, &document.definitions().sections),
            layout.pages.len().to_string(),
        )
    };
    resolve_fields_labeled(layout, &page_labels, &total_label, shaper);
    place_floats(layout, document, shaper, &fallback_config);
    crate::docs::layout::table_float::place_floating_tables(
        layout,
        document,
        shaper,
        &fallback_config,
        view.measure_fit().without_scroll(),
    );
    resolve_anchored_fields_labeled(layout, &page_labels, &total_label, shaper);
    if !view.is_reflow() {
        crate::docs::layout::line_number::place_line_numbers(layout, document, shaper);
        crate::docs::layout::watermark::place_watermarks(layout, document, shaper);
    }
    if view.is_reflow() {
        trim_reflow_tiles(layout);
    }
}

pub(crate) fn mirrored_page_config(
    config: &PageConfig,
    mirror_margins: bool,
    number: u32,
) -> PageConfig {
    let mut config = *config;
    if mirror_margins && number.is_multiple_of(2) {
        core::mem::swap(&mut config.margin_start, &mut config.margin_end);
    }
    config
}

pub(crate) fn apply_page_vertical_alignment(
    layout: &mut crate::docs::layout::page::PaginatedLayout,
    sections: &[SectionBoundary],
) {
    for page in &mut layout.pages {
        let Some(align) = sections
            .iter()
            .find(|section| section.id == page.section)
            .and_then(|section| section.vertical_alignment)
        else {
            continue;
        };
        if matches!(align, PageVerticalAlignment::Top) || page.placed.is_empty() {
            continue;
        }
        let content_top = page.content_area.origin.y;
        let content_bottom = content_top + page.content_area.size.height;
        let used_bottom = page
            .placed
            .iter()
            .map(|placed| placed.rect.origin.y + placed.rect.size.height)
            .max()
            .unwrap_or(content_top);
        let slack = content_bottom - used_bottom;
        if slack <= Twip::ZERO {
            continue;
        }
        match align {
            PageVerticalAlignment::Center => {
                let offset = Twip(slack.raw() / 2);
                for placed in &mut page.placed {
                    placed.rect.origin.y = placed.rect.origin.y + offset;
                }
            }
            PageVerticalAlignment::Bottom => {
                for placed in &mut page.placed {
                    placed.rect.origin.y = placed.rect.origin.y + slack;
                }
            }
            PageVerticalAlignment::Both => {
                let gaps = page.placed.len().saturating_sub(1);
                if gaps == 0 {
                    continue;
                }
                for (index, placed) in page.placed.iter_mut().enumerate() {
                    let offset = Twip((slack.raw() as i64 * index as i64 / gaps as i64) as i32);
                    placed.rect.origin.y = placed.rect.origin.y + offset;
                }
            }
            PageVerticalAlignment::Top => {}
        }
    }
}

fn paragraph_float_exclusions(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    plans: &[SectionPlan],
    layout: &crate::docs::layout::page::PaginatedLayout,
    fit: MeasureFit,
) -> ParagraphFloatExclusions {
    let wraps = body_wrap_rects(layout, document, shaper, &plans[0].config, fit);
    if wraps.is_empty() {
        return ParagraphFloatExclusions::new();
    }

    let body_order: BTreeMap<NodeId, usize> = document
        .body()
        .iter()
        .enumerate()
        .filter_map(|(index, block)| match block {
            BlockNode::Paragraph(paragraph) => Some((paragraph.id, index)),
            _ => None,
        })
        .collect();
    let body_table_ids: BTreeSet<NodeId> = document
        .body()
        .iter()
        .filter_map(|block| match block {
            BlockNode::Table(table) => Some(table.id),
            _ => None,
        })
        .collect();
    let mut paragraphs = Vec::new();
    for (page_index, page) in layout.pages.iter().enumerate() {
        for placed in &page.placed {
            match &placed.fragment {
                BlockFragment::Paragraph { id, .. } if body_order.contains_key(id) => {
                    paragraphs.push((page_index, *id, placed.rect));
                }
                BlockFragment::TableRow { table, cells, .. } if body_table_ids.contains(table) => {
                    collect_cell_paragraph_rects(cells, placed.rect, page_index, &mut paragraphs);
                }
                _ => {}
            }
        }
    }

    let mut exclusions = ParagraphFloatExclusions::new();
    for wrap in wraps {
        if !body_order.contains_key(&wrap.source) && !body_table_ids.contains(&wrap.source) {
            continue;
        }
        let left = wrap.rect.origin.x - emu_to_twip_extent(wrap.distances.start_emu);
        let right = wrap.rect.right() + emu_to_twip_extent(wrap.distances.end_emu);
        let (top, bottom) = match wrap.contour.as_deref().and_then(contour_span) {
            Some(span) => span,
            None => (
                wrap.rect.origin.y - emu_to_twip_extent(wrap.distances.top_emu),
                wrap.rect.bottom() + emu_to_twip_extent(wrap.distances.bottom_emu),
            ),
        };
        for (page_index, paragraph, rect) in &paragraphs {
            if *page_index != wrap.page_index || top >= rect.bottom() || bottom <= rect.origin.y {
                continue;
            }
            if let Some(bands) = &wrap.contour {
                let values = exclusions.entry(*paragraph).or_default();
                for band in contour_exclusions(
                    bands,
                    emu_to_twip_extent(wrap.distances.start_emu),
                    emu_to_twip_extent(wrap.distances.end_emu),
                    rect.origin.x,
                    rect.right(),
                    wrap.sides,
                    rect.origin.y,
                ) {
                    if band.top >= rect.size.height {
                        continue;
                    }
                    let exclusion = ParagraphFloatExclusion {
                        side: band.side,
                        width: band.width,
                        top: band.top,
                        height: band.bottom,
                    };
                    if !values.contains(&exclusion) {
                        values.push(exclusion);
                    }
                }
                continue;
            }
            let Some(resolved) =
                band_exclusion(left, right, rect.origin.x, rect.right(), wrap.sides)
            else {
                continue;
            };
            let exclusion = ParagraphFloatExclusion {
                side: resolved.side,
                width: resolved.width,
                top: Twip::ZERO,
                height: Twip((bottom.raw() - rect.origin.y.raw()).max(1)),
            };
            let values = exclusions.entry(*paragraph).or_default();
            if !values.contains(&exclusion) {
                values.push(exclusion);
            }
        }
    }
    exclusions
}

fn collect_cell_paragraph_rects(
    cells: &[CellFragment],
    row_rect: Rect,
    page_index: usize,
    out: &mut Vec<(usize, NodeId, Rect)>,
) {
    for cell in cells {
        if matches!(cell.vertical_merge, CellVerticalMerge::Continue) {
            continue;
        }
        if let Some(turned) = cell.turned_content(Point::new(
            row_rect.origin.x + cell.x,
            row_rect.origin.y + cell.cell_spacing.top,
        )) {
            for block in &cell.blocks {
                if let BlockFragment::Paragraph { id, .. } = block {
                    out.push((page_index, *id, turned.frame));
                }
            }
            continue;
        }
        let cell_height = cell.box_height(row_rect.size.height);
        let content_width =
            Twip((cell.width.raw() - cell.margins.start.raw() - cell.margins.end.raw()).max(1));
        let x = row_rect.origin.x + cell.x + cell.margins.start;
        let mut y = row_rect.origin.y + cell.cell_spacing.top + cell.content_y_offset(cell_height);
        for block in &cell.blocks {
            collect_block_paragraph_rects(block, Point::new(x, y), content_width, page_index, out);
            y = y + block.height();
        }
    }
}

fn collect_block_paragraph_rects(
    block: &BlockFragment,
    origin: Point,
    width: Twip,
    page_index: usize,
    out: &mut Vec<(usize, NodeId, Rect)>,
) {
    match block {
        BlockFragment::Paragraph { id, .. } => {
            out.push((
                page_index,
                *id,
                Rect::new(origin, Size::new(width, block.height())),
            ));
        }
        BlockFragment::TableRow { cells, .. } => {
            let row_rect = Rect::new(origin, Size::new(width, block.height()));
            collect_cell_paragraph_rects(cells, row_rect, page_index, out);
        }
    }
}

fn conservative_exclusions(
    first: &ParagraphFloatExclusions,
    second: &ParagraphFloatExclusions,
) -> ParagraphFloatExclusions {
    let mut result = ParagraphFloatExclusions::new();
    for source in [first, second] {
        for (paragraph, exclusions) in source {
            for exclusion in exclusions {
                let values = result.entry(*paragraph).or_default();
                if let Some(existing) = values.iter_mut().find(|existing| {
                    existing.side == exclusion.side && existing.top == exclusion.top
                }) {
                    existing.width = existing.width.max(exclusion.width);
                    existing.height = existing.height.max(exclusion.height);
                } else {
                    values.push(*exclusion);
                }
            }
        }
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn build_section_runs_cached(
    document: &Document,
    shaper: &dyn crate::docs::layout::text::LineShaper,
    plans: &[SectionPlan],
    cache: &mut GalleyCache,
    dirty: &DirtySet,
    labels: &NoteLabels,
    review_view: ReviewView,
    view: LayoutView,
    folds: &FoldSet,
) -> Vec<SectionRun> {
    let sections = &document.definitions().sections;
    let single_trailing_section = match sections.as_slice() {
        [] => true,
        [only] => {
            section_break_points(document.body(), sections).is_empty()
                && only.columns.count.max(1) == 1
        }
        _ => false,
    };
    if !single_trailing_section || !referenced_endnotes(document.body()).is_empty() {
        cache.discard_retention();
        return build_section_runs(document, shaper, plans, review_view, labels, view, folds);
    }
    let config = sections.last().map_or(plans[0].config, |last| {
        plan_for_section(plans, last.id).config
    });
    let layout = ColumnLayout::single(config.content_area());
    let mut galley = build_galley_cached_labeled(
        document,
        shaper,
        layout.flow_width(),
        cache,
        dirty,
        NoteFlow {
            label: None,
            labels: Some(labels),
        },
        review_view,
        folds,
        view.measure_fit(),
    );
    if crate::docs::layout::table_float::has_floating_table(document) {
        cache.refuse_retention();
    }
    crate::docs::layout::table_float::lift_floating_rows(&mut galley, document);
    if view.is_reflow() {
        suspend_page_break_constraints(&mut galley);
    }
    vec![SectionRun {
        config,
        layout,
        galley,
        column_galleys: Vec::new(),
        starts_new_page: true,
        start_parity: None,
        mirror_margins: !view.is_reflow() && document.definitions().settings.mirror_margins,
    }]
}

#[cfg(test)]
mod cached_pagination_tests {
    use super::*;
    use crate::docs::layout::shape::ParleyShaper;
    use crate::docs::model::NodeId;
    use crate::docs::model::v1::{
        BlockNode, CommentId, CommentRangeEnd, CommentRangeStart, Definitions, InlineNode, Note,
        NoteId, NoteKind, NoteReference, Paragraph, ParagraphProperties, Run, RunProperties,
    };

    fn node(id: u64) -> NodeId {
        NodeId::from_parts(id, 1).unwrap()
    }

    fn doc(texts: &[&str]) -> Document {
        let body = texts
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let id = i as u64 + 1;
                BlockNode::Paragraph(Paragraph {
                    id: node(id),
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![InlineNode::Run(Run {
                        id: node(id + 1_000),
                        properties: RunProperties::default().into(),
                        text: (*text).to_owned(),
                    })],
                })
            })
            .collect();
        Document::new(node(9_000), body, Definitions::default()).unwrap()
    }

    fn doc_with_endnote() -> Document {
        let endnote = NoteId::new(node(9_100));
        let mut definitions = Definitions::default();
        definitions.endnotes.insert(
            endnote,
            Note {
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: node(9_101),
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![InlineNode::Run(Run {
                        id: node(9_102),
                        properties: RunProperties::default().into(),
                        text: "cached endnote body".to_owned(),
                    })],
                })],
            },
        );
        let body = vec![
            BlockNode::Paragraph(Paragraph {
                id: node(9_103),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Run(Run {
                    id: node(9_104),
                    properties: RunProperties::default().into(),
                    text: "body".to_owned(),
                })],
            }),
            BlockNode::Paragraph(Paragraph {
                id: node(9_105),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::NoteReference(NoteReference {
                    id: node(9_106),
                    kind: NoteKind::Endnote,
                    note: endnote,
                })],
            }),
        ];
        Document::new(node(9_107), body, definitions).unwrap()
    }

    fn prose(n: usize) -> Vec<String> {
        (0..n)
            .map(|i| format!("Paragraph {i}. The quick brown fox jumps over the lazy dog."))
            .collect()
    }

    fn doc_with_comment_range(texts: &[&str], on: usize) -> Document {
        let comment = CommentId::new(node(5_000));
        let body = texts
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let id = i as u64 + 1;
                let run = InlineNode::Run(Run {
                    id: node(id + 1_000),
                    properties: RunProperties::default().into(),
                    text: (*text).to_owned(),
                });
                let inlines = if i == on {
                    vec![
                        InlineNode::CommentRangeStart(CommentRangeStart {
                            id: node(id + 2_000),
                            comment,
                        }),
                        run,
                        InlineNode::CommentRangeEnd(CommentRangeEnd {
                            id: node(id + 3_000),
                            comment,
                        }),
                    ]
                } else {
                    vec![run]
                };
                BlockNode::Paragraph(Paragraph {
                    id: node(id),
                    properties: ParagraphProperties::default().into(),
                    inlines,
                })
            })
            .collect();
        Document::new(node(9_000), body, Definitions::default()).unwrap()
    }

    #[test]
    fn cached_markup_matches_full_markup_after_an_edit() {
        let shaper = ParleyShaper::new();
        let before: Vec<String> = prose(60);
        let strs: Vec<&str> = before.iter().map(String::as_str).collect();
        let doc_before = doc_with_comment_range(&strs, 30);

        let mut cache = GalleyCache::new();
        let warm = paginate_document_view_cached(
            &doc_before,
            &shaper,
            &mut cache,
            &DirtySet::everything(),
            ReviewView::Markup,
        );
        assert_eq!(
            warm,
            paginate_document_view(&doc_before, &shaper, ReviewView::Markup),
            "a full-dirty cached markup build must equal the fresh markup build"
        );

        let mut after = before.clone();
        after[30] = "Paragraph 30. EDITED — a longer line that rewraps this paragraph.".to_owned();
        let strs_after: Vec<&str> = after.iter().map(String::as_str).collect();
        let doc_after = doc_with_comment_range(&strs_after, 30);

        let cached = paginate_document_view_cached(
            &doc_after,
            &shaper,
            &mut cache,
            &DirtySet::new(),
            ReviewView::Markup,
        );
        assert_eq!(
            cached,
            paginate_document_view(&doc_after, &shaper, ReviewView::Markup),
            "incremental markup re-pagination diverged from a full markup re-shape"
        );
        assert_eq!(
            cache.shaped_last_build(),
            1,
            "only the edited paragraph should have been re-shaped in the markup view"
        );
    }

    #[test]
    fn one_cache_serves_both_views() {
        let shaper = ParleyShaper::new();
        let texts: Vec<String> = prose(12);
        let strs: Vec<&str> = texts.iter().map(String::as_str).collect();
        let document = doc_with_comment_range(&strs, 4);

        let editing = paginate_document_view(&document, &shaper, ReviewView::Editing);
        let markup = paginate_document_view(&document, &shaper, ReviewView::Markup);
        assert_ne!(
            editing, markup,
            "this fixture must actually differ between the views, or the rest proves nothing"
        );

        let mut cache = GalleyCache::new();
        for round in 0..3 {
            assert_eq!(
                paginate_document_view_cached(
                    &document,
                    &shaper,
                    &mut cache,
                    &DirtySet::new(),
                    ReviewView::Editing,
                ),
                editing,
                "editing view wrong on round {round}"
            );
            assert_eq!(
                paginate_document_view_cached(
                    &document,
                    &shaper,
                    &mut cache,
                    &DirtySet::new(),
                    ReviewView::Markup,
                ),
                markup,
                "markup view wrong on round {round}"
            );
        }
    }

    #[test]
    fn the_cache_engages_on_a_document_with_a_trailing_section() {
        use crate::docs::model::v1::{
            DocGrid, NoteProperties, PageBorders, PageMargins, PageNumbering, PageSize,
            PaperSource, SectionBoundary, SectionColumns, SectionId,
        };

        let shaper = ParleyShaper::new();
        let texts: Vec<String> = prose(60);
        let with_section = |texts: &[String]| {
            let mut d = doc(&texts.iter().map(String::as_str).collect::<Vec<_>>());
            d.definitions_mut().sections = vec![SectionBoundary {
                id: SectionId::new(node(9_000)),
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
                page_numbering: PageNumbering::default(),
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
            }];
            d
        };

        let before = with_section(&texts);
        let mut cache = GalleyCache::new();
        let warm = paginate_document_cached(&before, &shaper, &mut cache, &DirtySet::everything());
        assert_eq!(
            warm,
            paginate_document(&before, &shaper),
            "a full-dirty cached build must equal the fresh build"
        );
        assert!(
            cache.len() > 1,
            "the cache must actually hold the document's paragraphs, got {}",
            cache.len()
        );

        let mut after_texts = texts.clone();
        after_texts[30] = "Paragraph 30. EDITED — a longer line that rewraps it.".to_owned();
        let after = with_section(&after_texts);

        let cached = paginate_document_cached(&after, &shaper, &mut cache, &DirtySet::new());
        assert_eq!(
            cached,
            paginate_document(&after, &shaper),
            "incremental re-pagination diverged from a full re-shape"
        );
        assert_eq!(
            cache.shaped_last_build(),
            1,
            "only the edited paragraph re-shapes; the cache was bypassed if this \
             is the whole document"
        );
    }

    #[test]
    fn cached_matches_full_after_a_paragraph_edit() {
        let shaper = ParleyShaper::new();
        let before: Vec<String> = prose(60);
        let doc_before = doc(&before.iter().map(String::as_str).collect::<Vec<_>>());

        let mut cache = GalleyCache::new();
        let warm =
            paginate_document_cached(&doc_before, &shaper, &mut cache, &DirtySet::everything());
        assert_eq!(
            warm,
            paginate_document(&doc_before, &shaper),
            "a full-dirty cached build must equal the fresh build"
        );

        let mut after = before.clone();
        after[30] = "Paragraph 30. EDITED — a longer line that rewraps this paragraph.".to_owned();
        let doc_after = doc(&after.iter().map(String::as_str).collect::<Vec<_>>());

        let cached = paginate_document_cached(&doc_after, &shaper, &mut cache, &DirtySet::new());
        let full = paginate_document(&doc_after, &shaper);
        assert_eq!(
            cached, full,
            "incremental re-pagination diverged from a full re-shape"
        );
        assert_eq!(
            cache.shaped_last_build(),
            1,
            "only the edited paragraph should have been re-shaped"
        );
    }

    #[test]
    fn cached_matches_full_after_a_paragraph_insert() {
        let shaper = ParleyShaper::new();
        let before = prose(40);
        let doc_before = doc(&before.iter().map(String::as_str).collect::<Vec<_>>());
        let mut cache = GalleyCache::new();
        let _ = paginate_document_cached(&doc_before, &shaper, &mut cache, &DirtySet::everything());

        let mut blocks = doc_before.body().to_vec();
        blocks.insert(
            20,
            BlockNode::Paragraph(Paragraph {
                id: node(900),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Run(Run {
                    id: node(1_900),
                    properties: RunProperties::default().into(),
                    text: "A newly inserted paragraph of prose.".to_owned(),
                })],
            }),
        );
        let doc_after = Document::new(node(9_000), blocks, Definitions::default()).unwrap();

        let cached = paginate_document_cached(&doc_after, &shaper, &mut cache, &DirtySet::new());
        assert_eq!(cached, paginate_document(&doc_after, &shaper));
        assert_eq!(
            cache.shaped_last_build(),
            1,
            "only the inserted paragraph should have been shaped"
        );
    }

    #[test]
    fn cached_matches_full_when_endnotes_are_appended() {
        let shaper = ParleyShaper::new();
        let doc = doc_with_endnote();
        let mut cache = GalleyCache::new();

        let cached = paginate_document_cached(&doc, &shaper, &mut cache, &DirtySet::everything());
        let full = paginate_document(&doc, &shaper);

        assert_eq!(
            cached, full,
            "cached pagination must preserve the synthetic endnote appendix"
        );
        assert!(
            cached
                .pages
                .iter()
                .flat_map(|page| page.placed.iter())
                .any(|placed| placed.fragment.node_id() == node(9_101)),
            "the referenced endnote body should remain visible through the cached entry point"
        );
    }
}

#[cfg(test)]
mod cross_paragraph_float_tests {
    use super::*;
    use crate::docs::layout::shape::ParleyShaper;
    use crate::docs::model::v1::{
        AnchorHorizontal, AnchorVertical, AnchoredDrawing, Definitions, DrawingAnchor, Extent,
        GridColumn, HorizontalAlign, HorizontalAnchor, HorizontalPosition, InlineNode, MediaId,
        MediaReference, Paragraph, ParagraphProperties, Run, RunProperties, Table, TableCell,
        TableCellProperties, TableProperties, TableRow, TableRowProperties, VerticalAlign,
        VerticalAnchor, VerticalPosition, WrapDistances, WrapMode,
    };

    fn node(id: u64) -> NodeId {
        NodeId::from_parts(81, id).unwrap()
    }

    fn paragraph(id: u64, text: String, extra: Vec<InlineNode>) -> BlockNode {
        let mut inlines = vec![InlineNode::Run(Run {
            id: node(id + 100),
            properties: RunProperties::default().into(),
            text,
        })];
        inlines.extend(extra);
        BlockNode::Paragraph(Paragraph {
            id: node(id),
            properties: ParagraphProperties::default().into(),
            inlines,
        })
    }

    fn floating_document() -> (Document, NodeId) {
        let media = MediaId::new(node(900));
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rIdFloat".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/float.png".to_owned(),
            },
        );
        let drawing = InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
            hyperlink: None,
            opacity: None,
            id: node(901),
            media,
            extent: Extent {
                width_emu: 1_500 * 635,
                height_emu: 1_800 * 635,
            },
            anchor: DrawingAnchor {
                horizontal: AnchorHorizontal {
                    relative_from: HorizontalAnchor::Margin,
                    position: HorizontalPosition::Align(HorizontalAlign::Left),
                },
                vertical: AnchorVertical {
                    relative_from: VerticalAnchor::Paragraph,
                    position: VerticalPosition::Align(VerticalAlign::Top),
                },
                wrap: WrapMode::Square,
                wrap_text: None,
                wrap_distances: WrapDistances::default(),
                wrap_polygon: None,
                behind_doc: false,
                allow_overlap: true,
            },
            descr: None,
            relative_height: None,
            crop: None,
            border: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
        }));
        let target = node(2);
        let prose = "following paragraph text wraps beside the floating object ".repeat(90);
        let document = Document::new(
            node(999),
            vec![
                paragraph(1, "anchor".to_owned(), vec![drawing]),
                paragraph(2, prose, Vec::new()),
                paragraph(3, "after".to_owned(), Vec::new()),
            ],
            definitions,
        )
        .unwrap();
        (document, target)
    }

    fn backward_margin_float_document() -> (Document, NodeId) {
        let media = MediaId::new(node(920));
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rIdBackwardFloat".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/backward-float.png".to_owned(),
            },
        );
        let drawing = InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
            hyperlink: None,
            opacity: None,
            id: node(921),
            media,
            extent: Extent {
                width_emu: 1_500 * 635,
                height_emu: 1_800 * 635,
            },
            anchor: DrawingAnchor {
                horizontal: AnchorHorizontal {
                    relative_from: HorizontalAnchor::Margin,
                    position: HorizontalPosition::Align(HorizontalAlign::Left),
                },
                vertical: AnchorVertical {
                    relative_from: VerticalAnchor::Margin,
                    position: VerticalPosition::Align(VerticalAlign::Top),
                },
                wrap: WrapMode::Square,
                wrap_text: None,
                wrap_distances: WrapDistances::default(),
                wrap_polygon: None,
                behind_doc: false,
                allow_overlap: true,
            },
            descr: None,
            relative_height: None,
            crop: None,
            border: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
        }));
        let target = node(11);
        let document = Document::new(
            node(998),
            vec![
                paragraph(
                    11,
                    "paragraph before its later anchor must wrap around the margin object "
                        .repeat(18),
                    Vec::new(),
                ),
                paragraph(12, "later anchor".to_owned(), vec![drawing]),
            ],
            definitions,
        )
        .unwrap();
        (document, target)
    }

    #[test]
    fn square_float_excludes_intersecting_lines_in_following_paragraph() {
        let (document, target) = floating_document();
        let shaper = ParleyShaper::new();
        let layout = paginate_document(&document, &shaper);
        assert_eq!(
            layout,
            paginate_document(&document, &shaper),
            "bounded float reflow must be deterministic"
        );

        let page = &layout.pages[0];
        let float = page.anchored.first().expect("placed anchored drawing");
        let placed = page
            .placed
            .iter()
            .find(|placed| placed.fragment.node_id() == target)
            .expect("following paragraph");
        let BlockFragment::Paragraph { lines, .. } = &placed.fragment else {
            panic!("target should be a paragraph");
        };

        let mut shifted = 0;
        let mut restored = 0;
        for line in &lines.lines {
            let Some(run) = line.runs.first() else {
                continue;
            };
            let baseline = placed.rect.origin.y + run.origin.y;
            let x = placed.rect.origin.x + run.origin.x;
            if baseline < float.rect.bottom() {
                assert!(
                    x >= float.rect.right(),
                    "line at y={} starts at {}, inside float ending at {}",
                    baseline.raw(),
                    x.raw(),
                    float.rect.right().raw()
                );
                shifted += 1;
            } else if run.origin.x == Twip::ZERO {
                restored += 1;
            }
        }
        assert!(
            shifted >= 2,
            "the float should affect multiple following lines"
        );
        assert!(
            restored >= 1,
            "full paragraph measure should return below the float"
        );

        let mut cache = GalleyCache::new();
        let cached =
            paginate_document_cached(&document, &shaper, &mut cache, &DirtySet::everything());
        assert_eq!(
            cached, layout,
            "cached entry point uses the same fixed point"
        );
    }

    #[test]
    fn margin_float_can_exclude_a_paragraph_before_its_anchor() {
        let (document, target) = backward_margin_float_document();
        let layout = paginate_document(&document, &ParleyShaper::new());
        let page = &layout.pages[0];
        let float = page.anchored.first().expect("placed anchored drawing");
        let placed = page
            .placed
            .iter()
            .find(|placed| placed.fragment.node_id() == target)
            .expect("paragraph before the anchor");
        let BlockFragment::Paragraph { lines, .. } = &placed.fragment else {
            panic!("target should be a paragraph");
        };

        let intersecting: Vec<_> = lines
            .lines
            .iter()
            .filter_map(|line| line.runs.first())
            .filter(|run| placed.rect.origin.y + run.origin.y < float.rect.bottom())
            .collect();
        assert!(
            intersecting.len() >= 2,
            "the margin float should intersect multiple earlier lines"
        );
        assert!(
            intersecting
                .iter()
                .all(|run| { placed.rect.origin.x + run.origin.x >= float.rect.right() })
        );
    }

    fn margin_float_over_table_cell_document() -> (Document, NodeId, NodeId) {
        let media = MediaId::new(node(940));
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rIdTableFloat".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/table-float.png".to_owned(),
            },
        );
        let drawing = InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
            hyperlink: None,
            opacity: None,
            id: node(941),
            media,
            extent: Extent {
                width_emu: 1_500 * 635,
                height_emu: 1_800 * 635,
            },
            anchor: DrawingAnchor {
                horizontal: AnchorHorizontal {
                    relative_from: HorizontalAnchor::Margin,
                    position: HorizontalPosition::Align(HorizontalAlign::Left),
                },
                vertical: AnchorVertical {
                    relative_from: VerticalAnchor::Margin,
                    position: VerticalPosition::Align(VerticalAlign::Top),
                },
                wrap: WrapMode::Square,
                wrap_text: None,
                wrap_distances: WrapDistances::default(),
                wrap_polygon: None,
                behind_doc: false,
                allow_overlap: true,
            },
            descr: None,
            relative_height: None,
            crop: None,
            border: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
        }));
        let table_id = node(950);
        let cell_paragraph = node(953);
        let table = BlockNode::Table(Box::new(Table {
            id: table_id,
            grid: vec![GridColumn {
                width_twips: Some(9_000),
            }],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![TableRow {
                id: node(951),
                properties: TableRowProperties::default(),
                cells: vec![TableCell {
                    id: node(952),
                    properties: TableCellProperties::default(),
                    blocks: vec![BlockNode::Paragraph(Paragraph {
                        id: cell_paragraph,
                        properties: ParagraphProperties::default().into(),
                        inlines: vec![InlineNode::Run(Run {
                            id: node(954),
                            properties: RunProperties::default().into(),
                            text: "table cell text wraps beside the page relative float "
                                .repeat(20),
                        })],
                    })],
                }],
            }],
        }));
        let document = Document::new(
            node(939),
            vec![paragraph(1, "anchor".to_owned(), vec![drawing]), table],
            definitions,
        )
        .unwrap();
        (document, table_id, cell_paragraph)
    }

    #[test]
    fn margin_float_excludes_a_paragraph_nested_in_a_table_cell() {
        let (document, table_id, target) = margin_float_over_table_cell_document();
        let shaper = ParleyShaper::new();
        let layout = paginate_document(&document, &shaper);

        let page = &layout.pages[0];
        let float = page.anchored.first().expect("placed anchored drawing");
        let placed_row = page
            .placed
            .iter()
            .find(|placed| {
                matches!(&placed.fragment, BlockFragment::TableRow { table, .. } if *table == table_id)
            })
            .expect("table row placed on the float's page");
        let BlockFragment::TableRow { cells, .. } = &placed_row.fragment else {
            unreachable!("matched above")
        };
        let cell = &cells[0];
        let cell_height = cell.box_height(placed_row.fragment.height());
        let content_origin = Point::new(
            placed_row.rect.origin.x + cell.x + cell.margins.start,
            placed_row.rect.origin.y + cell.cell_spacing.top + cell.content_y_offset(cell_height),
        );
        let BlockFragment::Paragraph { id, lines, .. } = &cell.blocks[0] else {
            panic!("expected the cell's paragraph fragment");
        };
        assert_eq!(*id, target);

        let mut shifted = 0;
        let mut restored = 0;
        for line in &lines.lines {
            let Some(run) = line.runs.first() else {
                continue;
            };
            let baseline = content_origin.y + run.origin.y;
            let x = content_origin.x + run.origin.x;
            if baseline < float.rect.bottom() {
                assert!(
                    x >= float.rect.right(),
                    "cell line at y={} starts at {}, inside float ending at {}",
                    baseline.raw(),
                    x.raw(),
                    float.rect.right().raw()
                );
                shifted += 1;
            } else if run.origin.x == Twip::ZERO {
                restored += 1;
            }
        }
        assert!(
            shifted >= 1,
            "the float should exclude at least one line inside the table cell"
        );
        assert!(
            restored >= 1,
            "the cell's full width should return below the float"
        );

        assert_eq!(
            layout,
            paginate_document(&document, &shaper),
            "bounded float reflow into a table cell must be deterministic"
        );
        let mut cache = GalleyCache::new();
        let cached =
            paginate_document_cached(&document, &shaper, &mut cache, &DirtySet::everything());
        assert_eq!(
            cached, layout,
            "cached entry point uses the same fixed point"
        );
    }
}
