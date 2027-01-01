use std::borrow::Cow;
use std::collections::{BTreeMap, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};

use crate::docs::model::NodeId;
use crate::docs::model::v1::EmphasisMark;
use crate::docs::model::v1::FormFieldKind;
use crate::docs::model::v1::NoteNumberMark;
use crate::docs::model::v1::TableGridMap;
use crate::docs::model::v1::UnderlineStyle;
use crate::docs::model::v1::{
    Alignment, AltChunk, BlockNode, BorderEdge, BreakKind, Color, ColorScheme, DefinitionMap,
    Definitions, DocGridType, Document, Drawing, DrawingAnchor, DropCapFrame, DropCapMode,
    EmbeddedKind, EmbeddedObject, Extent, FontScheme, FrameWrap, HeightRule, HighlightColor,
    HorizontalAlign, HorizontalAnchor, HorizontalPosition, HorizontalRule as ModelHorizontalRule,
    HorizontalRuleAlign, Indentation, InlineNode, InlineSdt, LevelSuffix, LineRule, MathExpression,
    MediaId, MediaReference, NoteKind, NoteReference, Paragraph, ParagraphProperties,
    ReviewProjection, RevisionKind, Rgba, RunFontHint, RunProperties, SchemeColor, SdtControlData,
    SectionBoundary, SectionId, SectionType, ShapeStroke, StyleId, Symbol, TabAlignment, TabLeader,
    TabStop, Table, TableBorders, TableCell, TableLayout, TableRow, TableRowProperties, TextBox,
    TextBoxAutoFit, TextBoxBodyProperties, TextBoxHorizontalOverflow, TextBoxVerticalAnchor,
    TextBoxVerticalOverflow, ThemeColorRef, VerticalAlignment, VerticalAnchor, VerticalPosition,
    WrapMode,
};
use crate::docs::model::v1::{BarPosition, GroupPosition, LimitPosition};

use crate::docs::model::v1::Chart;
use crate::docs::model::v1::PaginatedField;

use crate::docs::layout::block::BlockBorderSpace;
use crate::docs::layout::block::{
    BlockBorders, BlockFragment, BorderPattern, BoxMetrics, BreakControl, CellBorderReserve,
    CellBorders, CellBoxSpacing, CellContentMargins, CellFragment, CellVAlign, CellVerticalMerge,
    ParagraphDecor, ResolvedBorderSegment, ResolvedEdge,
};
use crate::docs::layout::block::{CellRotation, CellTurn};
use crate::docs::layout::cascade::overlay_cell_margins;
use crate::docs::layout::cascade::{
    StyleCascade, TableStyleLayer, overlay_table_borders, requested_font_family,
    requested_font_family_for, union_cnf,
};
use crate::docs::layout::chart;
use crate::docs::layout::fold::{BlockVisibility, FoldSet};
use crate::docs::layout::font_substitution::DeclaredFamilies;
use crate::docs::layout::font_substitution::GenericFamily;
use crate::docs::layout::incremental::{DirtySet, GalleyCache};
use crate::docs::layout::measure::FragmentMeasure;
use crate::docs::layout::measure::GalleySink;
use crate::docs::layout::measure::MeasureSink;
use crate::docs::layout::measure::WindowSink as MeasureWindowSink;
use crate::docs::layout::model::{ModelPos, ModelRange};
use crate::docs::layout::note_numbering::NoteLabels;
use crate::docs::layout::numbering::{self, NumberingState, PreparedMarker};
use crate::docs::layout::resolve::{FaceRequest, FontResolutionReport, FontResolver};
use crate::docs::layout::script::{self, ScriptSlot};
use crate::docs::layout::tabs::{self, FlowItem};
use crate::docs::layout::text::InlineTransform;
use crate::docs::layout::text::TabExtent;
use crate::docs::layout::text::{ChartPrimitive, InlineChart};
use crate::docs::layout::text::{
    Decoration, FieldKind, FieldMarker, FieldStyle, FontId, Glyph, GlyphRun, InlineFloatSide,
    InlineFloatSpec, InlineImage, InlineImageSpec, InlineMathSpec, InlineRule, InlineTextBox, Line,
    LineBreak, LineConstraints, LineLayout, LineShaper, NoteMarker, StyledRun, TextAlignment,
    TextBoxContentLayout, TextBoxStroke,
};
use crate::docs::layout::units::emu_to_twip_extent;
use crate::docs::layout::units::emu_to_twip_offset;
use crate::docs::layout::units::{Point, Size, Twip};
use crate::docs::layout::wrap_contour::{anchor_contour, contour_exclusions};
use crate::docs::layout::wrap_side::{band_exclusion, wrap_sides};
use crate::docs::model::v1::CnfStyle;
use crate::docs::model::v1::TableProperties;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ParagraphFloatExclusion {
    pub(crate) side: InlineFloatSide,
    pub(crate) width: Twip,
    pub(crate) top: Twip,
    pub(crate) height: Twip,
}

pub(crate) type ParagraphFloatExclusions = BTreeMap<NodeId, Vec<ParagraphFloatExclusion>>;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ReviewView {
    #[default]
    Editing,
    Markup,
}

const COMMENT_HIGHLIGHT: [u8; 4] = [255, 246, 176, 255];

const REVIEW_AUTHOR_FALLBACK: [u8; 4] = [0x5f, 0x63, 0x68, 0xff];

const REVIEW_AUTHOR_HUES: [[u8; 4]; 10] = [
    [0x1a, 0x73, 0xe8, 0xff],
    [0x18, 0x80, 0x38, 0xff],
    [0xd9, 0x30, 0x25, 0xff],
    [0x93, 0x34, 0xe6, 0xff],
    [0xe3, 0x74, 0x00, 0xff],
    [0x0b, 0x80, 0x43, 0xff],
    [0xa5, 0x0e, 0x0e, 0xff],
    [0x84, 0x30, 0xce, 0xff],
    [0xb0, 0x60, 0x00, 0xff],
    [0x12, 0x80, 0x5c, 0xff],
];

fn review_author_color(author: Option<&str>) -> [u8; 4] {
    let key = author.unwrap_or("").trim().to_lowercase();
    if key.is_empty() {
        return REVIEW_AUTHOR_FALLBACK;
    }
    let mut hash: u32 = 0x811c_9dc5;
    for ch in key.chars() {
        hash ^= ch as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    REVIEW_AUTHOR_HUES[(hash as usize) % REVIEW_AUTHOR_HUES.len()]
}

fn apply_revision_markup(items: &mut [FlowItem<'_>], kind: RevisionKind, author: Option<&str>) {
    let color = review_author_color(author);
    for item in items {
        if let FlowItem::Run(run) = item {
            run.color = color;
            match kind {
                RevisionKind::Deletion => run.decoration.strikethrough = true,
                RevisionKind::MoveFrom => run.decoration.double_strike = true,
                RevisionKind::Insertion => run.decoration.underline = true,
                RevisionKind::MoveTo => {
                    run.decoration.underline = true;
                    run.decoration.underline_style = UnderlineStyle::Double;
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MeasureFit {
    #[default]
    Bleed,
    Fit,
    Scroll,
}

impl MeasureFit {
    #[must_use]
    pub const fn without_scroll(self) -> Self {
        match self {
            Self::Scroll => Self::Fit,
            other => other,
        }
    }

    const fn fits_images(self) -> bool {
        matches!(self, Self::Fit | Self::Scroll)
    }
}

struct FlowCtx<'a> {
    review_view: ReviewView,
    fit: MeasureFit,
    folds: &'a FoldSet,
    suppress_above_level: Option<u8>,
    resolver: &'a FontResolver,
    scheme: Option<&'a FontScheme>,
    declared_fonts: &'a DeclaredFamilies,
    report: &'a mut FontResolutionReport,
    default_tab: Twip,
    media: &'a DefinitionMap<MediaId, MediaReference>,
    palette: Option<&'a ResolvedPalette>,
    cascade: StyleCascade<'a>,
    para_style: Option<StyleId>,
    table_style: Option<TableStyleLayer>,
    sections: &'a [SectionBoundary],
    definitions: &'a Definitions,
    numbering: NumberingState,
    resume_snapshot: Option<MeasureResume>,
    text_scale: u32,
    line_spacing_reduction: u32,
    line_grid: Option<LineGrid>,
    table_depth: u16,
    paragraph_float_exclusions: Option<&'a ParagraphFloatExclusions>,
    note_label: Option<&'a str>,
    note_labels: Option<&'a NoteLabels>,
    chart_index: ChartIndex<'a>,
}

#[derive(Debug, Default)]
enum ChartIndex<'a> {
    #[default]
    Unbuilt,
    Built(BTreeMap<NodeId, &'a Chart>),
}

impl<'a> ChartIndex<'a> {
    fn get(&mut self, definitions: &'a Definitions, object: NodeId) -> Option<&'a Chart> {
        if let Self::Unbuilt = self {
            *self = Self::Built(
                definitions
                    .charts
                    .iter()
                    .map(|(_, chart)| (chart.object, chart))
                    .collect(),
            );
        }
        match self {
            Self::Built(index) => index.get(&object).copied(),
            Self::Unbuilt => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct LineGrid {
    pitch: Twip,
    adjust_line_height_in_table: bool,
}

#[must_use]
pub(crate) fn line_grid_for_section(
    section: &SectionBoundary,
    adjust_line_height_in_table: bool,
) -> Option<LineGrid> {
    let enabled = matches!(
        section.doc_grid.grid_type,
        Some(DocGridType::Lines | DocGridType::LinesAndChars)
    );
    let pitch = section.doc_grid.line_pitch.filter(|pitch| *pitch > 0)?;
    enabled.then_some(LineGrid {
        pitch: Twip(pitch),
        adjust_line_height_in_table,
    })
}

pub(crate) fn single_section_line_grid(document: &Document) -> Option<LineGrid> {
    let [section] = document.definitions().sections.as_slice() else {
        return None;
    };
    line_grid_for_section(
        section,
        document.definitions().settings.adjust_line_height_in_table,
    )
}

#[must_use]
pub fn build_galley(
    document: &Document,
    shaper: &dyn LineShaper,
    content_width: Twip,
) -> Vec<BlockFragment> {
    build_galley_with_report(document, shaper, content_width).0
}

#[must_use]
pub fn build_galley_with_report(
    document: &Document,
    shaper: &dyn LineShaper,
    content_width: Twip,
) -> (Vec<BlockFragment>, FontResolutionReport) {
    build_galley_with_report_view(document, shaper, content_width, ReviewView::Editing)
}

#[must_use]
pub fn build_galley_with_report_view(
    document: &Document,
    shaper: &dyn LineShaper,
    content_width: Twip,
    review_view: ReviewView,
) -> (Vec<BlockFragment>, FontResolutionReport) {
    let resolver = FontResolver::new();
    let mut report = FontResolutionReport::new();
    let palette = document
        .definitions()
        .color_scheme
        .as_ref()
        .map(resolve_palette);
    let declared_fonts = DeclaredFamilies::from_font_table(&document.definitions().font_table);
    let mut ctx = FlowCtx {
        fit: MeasureFit::Bleed,
        review_view,
        resolver: &resolver,
        scheme: document.definitions().font_scheme.as_ref(),
        declared_fonts: &declared_fonts,
        report: &mut report,
        default_tab: tabs::default_tab_stop(document.definitions().settings.default_tab_stop),
        media: &document.definitions().media,
        palette: palette.as_ref(),
        cascade: StyleCascade::new(document.definitions()),
        para_style: None,
        table_style: None,
        sections: &document.definitions().sections,
        definitions: document.definitions(),
        numbering: NumberingState::new(),
        folds: &FoldSet::EMPTY,
        suppress_above_level: None,
        resume_snapshot: None,
        text_scale: 100_000,
        line_spacing_reduction: 0,
        line_grid: single_section_line_grid(document),
        table_depth: 0,
        paragraph_float_exclusions: None,
        note_label: None,
        note_labels: None,
        chart_index: ChartIndex::default(),
    };
    let (galley, _float_floor) = flow_blocks(document.body(), shaper, content_width, &mut ctx);
    (galley, report)
}

#[must_use]
pub fn build_galley_for_blocks(
    document: &Document,
    shaper: &dyn LineShaper,
    blocks: &[BlockNode],
    content_width: Twip,
) -> Vec<BlockFragment> {
    build_galley_for_blocks_inner(
        document,
        shaper,
        blocks,
        content_width,
        None,
        ReviewView::Editing,
        NoteFlow::default(),
        single_section_line_grid(document),
        &FoldSet::EMPTY,
        MeasureFit::Bleed,
    )
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NoteFlow<'a> {
    pub(crate) label: Option<&'a str>,
    pub(crate) labels: Option<&'a NoteLabels>,
}

impl<'a> NoteFlow<'a> {
    pub(crate) fn with_labels(labels: &'a NoteLabels) -> Self {
        Self {
            label: None,
            labels: Some(labels),
        }
    }
}

#[must_use]
pub(crate) fn build_galley_for_note_blocks(
    document: &Document,
    shaper: &dyn LineShaper,
    blocks: &[BlockNode],
    content_width: Twip,
    label: &str,
    labels: Option<&NoteLabels>,
    fit: MeasureFit,
) -> Vec<BlockFragment> {
    build_galley_for_blocks_inner(
        document,
        shaper,
        blocks,
        content_width,
        None,
        ReviewView::Editing,
        NoteFlow {
            label: Some(label),
            labels,
        },
        None,
        &FoldSet::EMPTY,
        fit,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_galley_for_blocks_inner(
    document: &Document,
    shaper: &dyn LineShaper,
    blocks: &[BlockNode],
    content_width: Twip,
    exclusions: Option<&ParagraphFloatExclusions>,
    review_view: ReviewView,
    notes: NoteFlow<'_>,
    line_grid: Option<LineGrid>,
    folds: &FoldSet,
    fit: MeasureFit,
) -> Vec<BlockFragment> {
    let mut galley = Vec::new();
    flow_body_into(
        document,
        shaper,
        blocks,
        content_width,
        exclusions,
        review_view,
        notes,
        line_grid,
        folds,
        fit,
        MeasureResume::default(),
        &mut galley,
        BlockMarks::Skip,
    );
    galley
}

#[allow(clippy::too_many_arguments)]
#[must_use]
pub(crate) fn flow_body_range(
    document: &Document,
    shaper: &dyn LineShaper,
    blocks: &[BlockNode],
    content_width: Twip,
    from_block: usize,
    keep: core::ops::Range<usize>,
    block_starts: &[u32],
    notes: NoteFlow<'_>,
    line_grid: Option<LineGrid>,
    folds: &FoldSet,
    fit: MeasureFit,
    resume: MeasureResume,
) -> (Vec<BlockFragment>, u32) {
    let from_block = from_block.min(blocks.len());
    let offset = block_starts.get(from_block).copied().unwrap_or_default() as usize;
    let to_block = block_starts
        .partition_point(|start| (*start as usize) < keep.end)
        .saturating_add(1)
        .clamp(from_block, blocks.len());
    let mut sink = MeasureWindowSink::new(offset, keep);
    flow_body_into(
        document,
        shaper,
        &blocks[from_block..to_block],
        content_width,
        None,
        ReviewView::Editing,
        notes,
        line_grid,
        folds,
        fit,
        resume,
        &mut sink,
        BlockMarks::Skip,
    );
    sink.finish()
}

#[derive(Clone, Debug, Default)]
pub struct MeasureResume {
    numbering: NumberingState,
    suppress_above_level: Option<u8>,
}

#[allow(clippy::too_many_arguments)]
#[must_use]
pub(crate) fn build_measures_for_blocks_resumed(
    document: &Document,
    shaper: &dyn LineShaper,
    blocks: &[BlockNode],
    content_width: Twip,
    exclusions: Option<&ParagraphFloatExclusions>,
    review_view: ReviewView,
    notes: NoteFlow<'_>,
    line_grid: Option<LineGrid>,
    folds: &FoldSet,
    fit: MeasureFit,
    resume: MeasureResume,
) -> (Vec<FragmentMeasure>, Vec<u32>, MeasureResume) {
    let mut sink = MeasureSink::new();
    let next = flow_body_into(
        document,
        shaper,
        blocks,
        content_width,
        exclusions,
        review_view,
        notes,
        line_grid,
        folds,
        fit,
        resume,
        &mut sink,
        BlockMarks::Record,
    );
    let (measures, block_starts) = sink.finish_with_block_marks();
    (measures, block_starts, next)
}

#[allow(clippy::too_many_arguments)]
fn flow_body_into<S: GalleySink + ?Sized>(
    document: &Document,
    shaper: &dyn LineShaper,
    blocks: &[BlockNode],
    content_width: Twip,
    exclusions: Option<&ParagraphFloatExclusions>,
    review_view: ReviewView,
    notes: NoteFlow<'_>,
    line_grid: Option<LineGrid>,
    folds: &FoldSet,
    fit: MeasureFit,
    resume: MeasureResume,
    sink: &mut S,
    marks: BlockMarks,
) -> MeasureResume {
    let resolver = FontResolver::new();
    let mut report = FontResolutionReport::new();
    let palette = document
        .definitions()
        .color_scheme
        .as_ref()
        .map(resolve_palette);
    let declared_fonts = DeclaredFamilies::from_font_table(&document.definitions().font_table);
    let mut ctx = FlowCtx {
        fit,
        review_view,
        resolver: &resolver,
        scheme: document.definitions().font_scheme.as_ref(),
        declared_fonts: &declared_fonts,
        report: &mut report,
        default_tab: tabs::default_tab_stop(document.definitions().settings.default_tab_stop),
        media: &document.definitions().media,
        palette: palette.as_ref(),
        cascade: StyleCascade::new(document.definitions()),
        para_style: None,
        table_style: None,
        sections: &document.definitions().sections,
        definitions: document.definitions(),
        numbering: resume.numbering,
        folds,
        suppress_above_level: resume.suppress_above_level,
        resume_snapshot: None,
        text_scale: 100_000,
        line_spacing_reduction: 0,
        line_grid,
        table_depth: 0,
        paragraph_float_exclusions: exclusions,
        note_label: notes.label,
        note_labels: notes.labels,
        chart_index: ChartIndex::default(),
    };
    flow_blocks_into(blocks, shaper, content_width, &mut ctx, sink, marks);
    ctx.resume_snapshot.take().unwrap_or(MeasureResume {
        numbering: ctx.numbering,
        suppress_above_level: ctx.suppress_above_level,
    })
}

#[must_use]
pub fn flow_header_footer(
    document: &Document,
    blocks: &[BlockNode],
    shaper: &dyn LineShaper,
    content_width: Twip,
) -> Vec<BlockFragment> {
    flow_running_blocks(
        document,
        blocks,
        shaper,
        content_width,
        100_000,
        0,
        NoteFlow::default(),
    )
}

#[must_use]
pub(crate) fn flow_header_footer_labeled(
    document: &Document,
    blocks: &[BlockNode],
    shaper: &dyn LineShaper,
    content_width: Twip,
    labels: &NoteLabels,
) -> Vec<BlockFragment> {
    flow_running_blocks(
        document,
        blocks,
        shaper,
        content_width,
        100_000,
        0,
        NoteFlow {
            label: None,
            labels: Some(labels),
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn flow_running_blocks(
    document: &Document,
    blocks: &[BlockNode],
    shaper: &dyn LineShaper,
    content_width: Twip,
    text_scale: u32,
    line_spacing_reduction: u32,
    notes: NoteFlow<'_>,
) -> Vec<BlockFragment> {
    let resolver = FontResolver::new();
    let mut report = FontResolutionReport::new();
    let palette = document
        .definitions()
        .color_scheme
        .as_ref()
        .map(resolve_palette);
    let declared_fonts = DeclaredFamilies::from_font_table(&document.definitions().font_table);
    let mut ctx = FlowCtx {
        fit: MeasureFit::Bleed,
        review_view: ReviewView::Editing,
        resolver: &resolver,
        scheme: document.definitions().font_scheme.as_ref(),
        declared_fonts: &declared_fonts,
        report: &mut report,
        default_tab: tabs::default_tab_stop(document.definitions().settings.default_tab_stop),
        media: &document.definitions().media,
        palette: palette.as_ref(),
        cascade: StyleCascade::new(document.definitions()),
        para_style: None,
        table_style: None,
        sections: &[],
        definitions: document.definitions(),
        numbering: NumberingState::new(),
        folds: &FoldSet::EMPTY,
        suppress_above_level: None,
        resume_snapshot: None,
        text_scale,
        line_spacing_reduction,
        line_grid: None,
        table_depth: 0,
        paragraph_float_exclusions: None,
        note_label: notes.label,
        note_labels: notes.labels,
        chart_index: ChartIndex::default(),
    };
    flow_blocks(blocks, shaper, content_width, &mut ctx).0
}

#[must_use]
pub fn build_galley_cached(
    document: &Document,
    shaper: &dyn LineShaper,
    content_width: Twip,
    cache: &mut GalleyCache,
    dirty: &DirtySet,
) -> Vec<BlockFragment> {
    build_galley_cached_labeled(
        document,
        shaper,
        content_width,
        cache,
        dirty,
        NoteFlow::default(),
        ReviewView::Editing,
        &FoldSet::EMPTY,
        MeasureFit::Bleed,
    )
}

#[must_use]
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_galley_cached_labeled(
    document: &Document,
    shaper: &dyn LineShaper,
    content_width: Twip,
    cache: &mut GalleyCache,
    dirty: &DirtySet,
    notes: NoteFlow<'_>,
    review_view: ReviewView,
    folds: &FoldSet,
    fit: MeasureFit,
) -> Vec<BlockFragment> {
    if contains_drop_cap_pair(document.body(), &StyleCascade::new(document.definitions())) {
        cache.discard_retention();
        return build_galley_for_blocks_inner(
            document,
            shaper,
            document.body(),
            content_width,
            None,
            review_view,
            notes,
            single_section_line_grid(document),
            folds,
            fit,
        );
    }
    let resolver = FontResolver::new();
    let mut report = FontResolutionReport::new();
    let palette = document
        .definitions()
        .color_scheme
        .as_ref()
        .map(resolve_palette);
    let declared_fonts = DeclaredFamilies::from_font_table(&document.definitions().font_table);
    let mut ctx = FlowCtx {
        fit,
        review_view,
        resolver: &resolver,
        scheme: document.definitions().font_scheme.as_ref(),
        declared_fonts: &declared_fonts,
        report: &mut report,
        default_tab: tabs::default_tab_stop(document.definitions().settings.default_tab_stop),
        media: &document.definitions().media,
        palette: palette.as_ref(),
        cascade: StyleCascade::new(document.definitions()),
        para_style: None,
        table_style: None,
        sections: &document.definitions().sections,
        definitions: document.definitions(),
        numbering: NumberingState::new(),
        folds,
        suppress_above_level: None,
        resume_snapshot: None,
        text_scale: 100_000,
        line_spacing_reduction: 0,
        line_grid: single_section_line_grid(document),
        table_depth: 0,
        paragraph_float_exclusions: None,
        note_label: notes.label,
        note_labels: notes.labels,
        chart_index: ChartIndex::default(),
    };
    let labels_generation = notes.labels.map_or(0, NoteLabels::fingerprint);
    cache.begin_build(
        content_width,
        review_view == ReviewView::Markup,
        labels_generation,
        folds.fingerprint(),
        dirty,
    );
    let mut galley = Vec::new();
    let mut suppress = None;
    for (block_index, block) in document.body().iter().enumerate() {
        let block_start = galley.len();
        let fold_step = crate::docs::layout::fold::step(
            &mut suppress,
            block,
            folds,
            ctx.definitions,
            &ctx.cascade,
        );
        if fold_step.visibility == BlockVisibility::Hidden {
            let id = match block {
                BlockNode::Paragraph(paragraph) => paragraph.id,
                BlockNode::Table(table) => table.id,
                BlockNode::Sdt(sdt) => sdt.id,
                BlockNode::AltChunk(chunk) => chunk.id,
            };
            advance_hidden_structure(block, fold_step.effective.as_ref(), &mut ctx);
            cache.note_block(id, block_start, 0, 0, true, false);
            continue;
        }
        match block {
            BlockNode::Paragraph(paragraph) => {
                let mut reused = cache.reuse_block(block_index, paragraph.id, dirty);
                if !cfg!(debug_assertions)
                    && let Some(block) = reused.take()
                {
                    let produced = block.fragments.len();
                    galley.extend(block.fragments);
                    cache.note_block(paragraph.id, block_start, produced, block.hash, true, false);
                    continue;
                }
                ctx.para_style = ctx.cascade.paragraph_style(&paragraph.properties);
                let mut props = ctx.cascade.resolve_paragraph(&paragraph.properties);
                let mut items = Vec::new();
                collect_items(
                    &paragraph.inlines,
                    &mut items,
                    shaper,
                    content_width,
                    &mut ctx,
                );
                prepend_paragraph_float_exclusions(paragraph.id, &mut items, &ctx);
                normalize_float_barriers(&mut items);
                let numbered = props.numbering.is_some();
                let (constraints, marker) =
                    prepare_list_marker(paragraph.id, &mut props, content_width, &mut ctx, shaper);
                let shape = ShapeInputs {
                    items: &items,
                    tab_stops: &props.tabs,
                    default_tab: ctx.default_tab,
                    constraints,
                };
                let box_metrics = box_metrics(&props);
                let break_control = paragraph_break_control(&props, &paragraph.inlines);
                let decor = paragraph_decor(&props, content_width);
                let has_text_box = items.iter().any(|i| matches!(i, FlowItem::TextBox { .. }));
                let has_chart = items.iter().any(|i| matches!(i, FlowItem::Chart { .. }));
                let has_note_reference = items
                    .iter()
                    .any(|i| matches!(i, FlowItem::NoteReference(_)));
                let uncacheable = has_text_box || has_chart || numbered || has_note_reference;
                let mark_size = props.mark_run.as_deref().and_then(|r| r.size_half_points);
                let hash = paragraph_hash(
                    paragraph.id,
                    &shape,
                    box_metrics,
                    break_control,
                    decor,
                    ctx.para_style,
                    mark_size,
                );

                if let Some(block) = reused {
                    debug_assert_eq!(
                        block.hash, hash,
                        "a reused galley fragment must be what the fresh path \
                         would build for paragraph {:?}",
                        paragraph.id
                    );
                    debug_assert!(
                        !uncacheable && !numbered,
                        "paragraph {:?} was retained as reusable but is not",
                        paragraph.id
                    );
                    let produced = block.fragments.len();
                    galley.extend(block.fragments);
                    cache.note_block(paragraph.id, block_start, produced, block.hash, true, false);
                    continue;
                }
                if !uncacheable && let Some(fragment) = cache.reusable(paragraph.id, hash, dirty) {
                    let mut fragment = fragment.clone();
                    apply_section_break_to_fragment(&mut fragment, &paragraph.properties, &ctx);
                    galley.push(fragment);
                    cache.note_block(paragraph.id, block_start, 1, hash, true, true);
                    continue;
                }
                let range = ModelRange::new(
                    ModelPos::new(paragraph.id, 0),
                    ModelPos::new(paragraph.id, 0),
                );
                let mut lines = shape_paragraph_items(
                    shaper,
                    shape.items,
                    shape.tab_stops,
                    shape.default_tab,
                    shape.constraints,
                    range,
                );
                if let Some(marker) = marker {
                    marker.inject(&mut lines, range);
                }
                ensure_nonempty_paragraph(
                    &mut lines,
                    &props,
                    &mut ctx,
                    shaper,
                    content_width,
                    range,
                );
                let fragment = BlockFragment::Paragraph {
                    id: paragraph.id,
                    lines,
                    box_metrics,
                    break_control,
                    decor,
                };
                if !uncacheable {
                    cache.store(paragraph.id, hash, fragment.clone());
                }
                let mut fragment = fragment;
                apply_section_break_to_fragment(&mut fragment, &paragraph.properties, &ctx);
                galley.push(fragment);
                cache.note_block(
                    paragraph.id,
                    block_start,
                    1,
                    hash,
                    !uncacheable && !numbered,
                    true,
                );
            }
            BlockNode::Table(table) => {
                flow_table(table, shaper, content_width, &mut galley, &mut ctx);
                let produced = galley.len() - block_start;
                cache.note_block(table.id, block_start, produced, 0, false, true);
            }
            BlockNode::Sdt(sdt) => {
                galley.extend(flow_blocks(&sdt.blocks, shaper, content_width, &mut ctx).0);
                let produced = galley.len() - block_start;
                cache.note_block(sdt.id, block_start, produced, 0, false, true);
            }
            BlockNode::AltChunk(chunk) => {
                galley.push(alt_chunk_fragment(chunk, shaper, content_width, &mut ctx));
                cache.note_block(chunk.id, block_start, 1, 0, false, true);
            }
        }
    }
    cache.end_build();
    galley
}

struct ShapeInputs<'a> {
    items: &'a [FlowItem<'a>],
    tab_stops: &'a [TabStop],
    default_tab: Twip,
    constraints: LineConstraints,
}

const fn tab_alignment_key(alignment: TabAlignment) -> u8 {
    match alignment {
        TabAlignment::Start => 0,
        TabAlignment::Center => 1,
        TabAlignment::End => 2,
        TabAlignment::Decimal => 3,
        TabAlignment::Bar => 4,
        TabAlignment::Clear => 5,
    }
}

const fn tab_leader_key(leader: Option<TabLeader>) -> u8 {
    match leader {
        None => 0,
        Some(TabLeader::Dot) => 1,
        Some(TabLeader::Hyphen) => 2,
        Some(TabLeader::Underscore) => 3,
        Some(TabLeader::MiddleDot) => 4,
        Some(TabLeader::Heavy) => 5,
    }
}

const fn break_kind_key(kind: BreakKind) -> u8 {
    match kind {
        BreakKind::Line => 0,
        BreakKind::Page => 1,
        BreakKind::Column => 2,
    }
}

fn paragraph_hash(
    id: crate::docs::model::NodeId,
    shape: &ShapeInputs<'_>,
    box_metrics: BoxMetrics,
    break_control: BreakControl,
    decor: ParagraphDecor,
    style: Option<StyleId>,
    mark_size: Option<u32>,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    id.as_u128().hash(&mut hasher);
    style.map(|s| s.node_id().as_u128()).hash(&mut hasher);
    mark_size.hash(&mut hasher);
    for item in shape.items {
        match item {
            FlowItem::Run(run) => {
                0u8.hash(&mut hasher);
                run.text.hash(&mut hasher);
                run.requested_family.hash(&mut hasher);
                run.font.0.hash(&mut hasher);
                run.size.0.hash(&mut hasher);
                run.character_scale_percent.hash(&mut hasher);
                run.bold.hash(&mut hasher);
                run.italic.hash(&mut hasher);
                run.letter_spacing.0.hash(&mut hasher);
                run.color.hash(&mut hasher);
                hash_decoration(&run.decoration, &mut hasher);
                run.highlight.hash(&mut hasher);
                run.shading.hash(&mut hasher);
                run.baseline_shift.0.hash(&mut hasher);
            }
            FlowItem::Tab => 1u8.hash(&mut hasher),
            FlowItem::PositionalTab {
                alignment,
                relative_to,
                leader,
            } => {
                8u8.hash(&mut hasher);
                (*alignment as u8).hash(&mut hasher);
                (*relative_to as u8).hash(&mut hasher);
                (*leader as u8).hash(&mut hasher);
            }
            FlowItem::Break(kind) => {
                2u8.hash(&mut hasher);
                break_kind_key(*kind).hash(&mut hasher);
            }
            FlowItem::Image {
                media,
                size,
                crop,
                opacity,
                transform,
            } => {
                3u8.hash(&mut hasher);
                transform.rotation.hash(&mut hasher);
                transform.flip_h.hash(&mut hasher);
                transform.flip_v.hash(&mut hasher);
                media.hash(&mut hasher);
                size.width.0.hash(&mut hasher);
                size.height.0.hash(&mut hasher);
                crop.map(|c| (c.left, c.top, c.right, c.bottom))
                    .hash(&mut hasher);
                opacity.hash(&mut hasher);
            }
            FlowItem::Math { size, runs, rules } => {
                11u8.hash(&mut hasher);
                size.width.0.hash(&mut hasher);
                size.height.0.hash(&mut hasher);
                for run in runs {
                    run.font.0.hash(&mut hasher);
                    run.size.0.hash(&mut hasher);
                    run.origin.x.0.hash(&mut hasher);
                    run.origin.y.0.hash(&mut hasher);
                    for glyph in &run.glyphs {
                        glyph.id.hash(&mut hasher);
                        glyph.advance.0.hash(&mut hasher);
                    }
                }
                for rule in rules {
                    rule.origin.x.0.hash(&mut hasher);
                    rule.origin.y.0.hash(&mut hasher);
                    rule.size.width.0.hash(&mut hasher);
                    rule.size.height.0.hash(&mut hasher);
                }
            }
            FlowItem::Field {
                kind,
                value,
                style,
                model_len,
            } => {
                4u8.hash(&mut hasher);
                model_len.hash(&mut hasher);
                (*kind as u8).hash(&mut hasher);
                value.hash(&mut hasher);
                style.font.0.hash(&mut hasher);
                style.size.0.hash(&mut hasher);
                style.character_scale_percent.hash(&mut hasher);
                style.color.hash(&mut hasher);
                style.bold.hash(&mut hasher);
                style.italic.hash(&mut hasher);
                style.letter_spacing.0.hash(&mut hasher);
                hash_decoration(&style.decoration, &mut hasher);
            }
            FlowItem::TextBox {
                size, border, fill, ..
            } => {
                5u8.hash(&mut hasher);
                size.width.0.hash(&mut hasher);
                size.height.0.hash(&mut hasher);
                border.hash(&mut hasher);
                fill.hash(&mut hasher);
            }
            FlowItem::HorizontalRule(rule) => {
                6u8.hash(&mut hasher);
                rule.origin.x.0.hash(&mut hasher);
                rule.size.width.0.hash(&mut hasher);
                rule.size.height.0.hash(&mut hasher);
                rule.color.hash(&mut hasher);
            }
            FlowItem::FloatBarrier { height } => {
                7u8.hash(&mut hasher);
                height.0.hash(&mut hasher);
            }
            FlowItem::FloatExclusion {
                side,
                width,
                top,
                height,
            } => {
                9u8.hash(&mut hasher);
                (*side as u8).hash(&mut hasher);
                width.0.hash(&mut hasher);
                top.0.hash(&mut hasher);
                height.0.hash(&mut hasher);
            }
            FlowItem::NoteReference(marker) => {
                10u8.hash(&mut hasher);
                (marker.kind as u8).hash(&mut hasher);
                marker.note.node_id().as_u128().hash(&mut hasher);
            }
            FlowItem::Chart {
                size,
                primitives,
                model_len,
            } => {
                11u8.hash(&mut hasher);
                size.width.0.hash(&mut hasher);
                size.height.0.hash(&mut hasher);
                primitives.len().hash(&mut hasher);
                model_len.hash(&mut hasher);
            }
        }
    }
    for stop in shape.tab_stops {
        stop.position_twips.hash(&mut hasher);
        tab_alignment_key(stop.alignment).hash(&mut hasher);
        tab_leader_key(stop.leader).hash(&mut hasher);
    }
    shape.default_tab.0.hash(&mut hasher);
    let constraints = &shape.constraints;
    constraints.max_width.0.hash(&mut hasher);
    constraints.margin_width.0.hash(&mut hasher);
    constraints.indent_start.0.hash(&mut hasher);
    constraints.rtl.hash(&mut hasher);
    (constraints.alignment as u8).hash(&mut hasher);
    constraints.line_height_percent.hash(&mut hasher);
    constraints.line_at_least.map(|t| t.0).hash(&mut hasher);
    constraints.line_exact.map(|t| t.0).hash(&mut hasher);
    constraints.line_grid_pitch.map(|t| t.0).hash(&mut hasher);
    constraints.first_line_indent.0.hash(&mut hasher);
    box_metrics.space_before.0.hash(&mut hasher);
    box_metrics.space_after.0.hash(&mut hasher);
    box_metrics.indent_start.0.hash(&mut hasher);
    box_metrics.indent_end.0.hash(&mut hasher);
    break_control.page_break_before.hash(&mut hasher);
    break_control.keep_next.hash(&mut hasher);
    break_control.keep_lines.hash(&mut hasher);
    break_control.widow_control.hash(&mut hasher);
    decor.shading.hash(&mut hasher);
    decor.width.0.hash(&mut hasher);
    decor.space.top.0.hash(&mut hasher);
    decor.space.bottom.0.hash(&mut hasher);
    decor.space.start.0.hash(&mut hasher);
    decor.space.end.0.hash(&mut hasher);
    for e in [
        decor.borders.top,
        decor.borders.bottom,
        decor.borders.start,
        decor.borders.end,
    ]
    .into_iter()
    .flatten()
    {
        e.color.hash(&mut hasher);
        e.width.0.hash(&mut hasher);
        e.pattern.hash(&mut hasher);
    }
    hasher.finish()
}

struct ContextualNeighbor {
    galley_index: usize,
    style: Option<StyleId>,
    contextual: bool,
}

fn collapse_contextual_spacing<S: GalleySink + ?Sized>(
    galley: &mut S,
    current: &ContextualNeighbor,
    prev: &ContextualNeighbor,
) {
    debug_assert_eq!(
        prev.galley_index + 1,
        current.galley_index,
        "contextual spacing may only collapse two ADJACENT fragments"
    );
    if prev.style != current.style {
        return;
    }
    if current.contextual {
        galley.zero_space_before(current.galley_index);
    }
    if prev.contextual {
        galley.zero_space_after(prev.galley_index);
    }
}

fn flow_blocks(
    blocks: &[BlockNode],
    shaper: &dyn LineShaper,
    width: Twip,
    ctx: &mut FlowCtx,
) -> (Vec<BlockFragment>, Twip) {
    let mut galley = Vec::new();
    let float_floor = flow_blocks_into(blocks, shaper, width, ctx, &mut galley, BlockMarks::Skip);
    (galley, float_floor)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BlockMarks {
    Record,
    Skip,
}

fn flow_blocks_into<S: GalleySink + ?Sized>(
    blocks: &[BlockNode],
    shaper: &dyn LineShaper,
    width: Twip,
    ctx: &mut FlowCtx,
    galley: &mut S,
    marks: BlockMarks,
) -> Twip {
    let base_height = galley.stacked_height();
    let mut index = 0;
    let mut float_floor = Twip::ZERO;
    let mut prev_para: Option<ContextualNeighbor> = None;
    let mut active_carries: Vec<ParagraphFloatExclusion> = Vec::new();
    let mut suppress = ctx.suppress_above_level.take();
    let outer_note_label = ctx.note_label;
    let note_labels = ctx.note_labels;
    let mut in_endnotes = false;
    while index < blocks.len() {
        let mut endnote_separator_due = false;
        if let Some(label) =
            note_labels.and_then(|labels| labels.endnote_body_label(block_node_id(&blocks[index])))
        {
            ctx.note_label = Some(label);
            endnote_separator_due = !in_endnotes;
            in_endnotes = true;
        }
        if endnote_separator_due {
            prev_para = None;
        }
        if marks == BlockMarks::Record {
            galley.mark_block();
            if index + 2 == blocks.len() {
                ctx.resume_snapshot = Some(MeasureResume {
                    numbering: ctx.numbering.clone(),
                    suppress_above_level: suppress,
                });
            }
        }
        let fold_step = crate::docs::layout::fold::step(
            &mut suppress,
            &blocks[index],
            ctx.folds,
            ctx.definitions,
            &ctx.cascade,
        );
        if fold_step.visibility == BlockVisibility::Hidden {
            advance_hidden_structure(&blocks[index], fold_step.effective.as_ref(), ctx);
            index += 1;
            continue;
        }
        if let (BlockNode::Paragraph(drop_cap), Some(BlockNode::Paragraph(body))) =
            (&blocks[index], blocks.get(index + 1))
            && suppress.is_none()
            && let Some(frame) =
                effective_drop_cap_frame(drop_cap, &ctx.cascade, ctx.table_style.as_ref())
            && is_single_character_drop_cap(drop_cap)
            && supports_drop_cap_layout(frame)
        {
            let mut drop_fragment = flow_paragraph(drop_cap, shaper, width, ctx, &[], true);
            let exclusion = collapse_drop_cap_fragment(&mut drop_fragment, frame);
            let drop_height = drop_fragment.height();
            galley.push(drop_fragment);
            let mut exclusions: Vec<ParagraphFloatExclusion> = active_carries
                .iter()
                .filter(|carry| carry.height.raw() > 0)
                .copied()
                .collect();
            exclusions.extend(exclusion);
            let body_fragment = flow_paragraph(body, shaper, width, ctx, &exclusions, false);
            let consumed = Twip(drop_height.raw() + body_fragment.height().raw());
            if marks == BlockMarks::Record {
                galley.mark_block();
            }
            galley.push(body_fragment);
            decrement_wrap_carries(&mut active_carries, consumed);
            prev_para = None;
            index += 2;
            continue;
        }

        let block = &blocks[index];
        match block {
            BlockNode::Paragraph(paragraph) => {
                let style = ctx.cascade.paragraph_style(&paragraph.properties);
                let contextual = ctx
                    .cascade
                    .resolve_paragraph(&paragraph.properties)
                    .contextual_spacing
                    .unwrap_or(false);
                let galley_index = GalleySink::len(galley);
                if let Some(clearance) = paragraph_wrap_carries(paragraph, width)
                    .iter()
                    .map(|carry| carry.height)
                    .max()
                {
                    let anchor_top = galley.stacked_height() - base_height;
                    float_floor = float_floor.max(anchor_top + clearance);
                }
                let mut fragment =
                    flow_paragraph_with_carries(paragraph, shaper, width, ctx, &mut active_carries);
                if endnote_separator_due {
                    add_endnote_separator(&mut fragment, width);
                }
                galley.push(fragment);
                let current = ContextualNeighbor {
                    galley_index,
                    style,
                    contextual,
                };
                if let Some(prev) = &prev_para {
                    collapse_contextual_spacing(galley, &current, prev);
                }
                prev_para = Some(current);
            }
            BlockNode::Table(table) => {
                flow_table(table, shaper, width, galley, ctx);
                prev_para = None;
                active_carries.clear();
            }
            BlockNode::Sdt(sdt) => {
                let sdt_top = galley.stacked_height() - base_height;
                let sub_floor =
                    flow_blocks_into(&sdt.blocks, shaper, width, ctx, galley, BlockMarks::Skip);
                float_floor = float_floor.max(sdt_top + sub_floor);
                prev_para = None;
                active_carries.clear();
            }
            BlockNode::AltChunk(chunk) => {
                galley.push(alt_chunk_fragment(chunk, shaper, width, ctx));
                prev_para = None;
                active_carries.clear();
            }
        }
        index += 1;
    }
    ctx.suppress_above_level = suppress;
    ctx.note_label = outer_note_label;
    float_floor
}

fn add_endnote_separator(fragment: &mut BlockFragment, width: Twip) {
    let BlockFragment::Paragraph {
        lines, box_metrics, ..
    } = fragment
    else {
        return;
    };
    let Some(first) = lines.lines.first_mut() else {
        return;
    };
    let band = first.height.max(Twip(1));
    let thickness = crate::docs::layout::compose::FOOTNOTE_SEPARATOR_WIDTH;
    first.rules.push(InlineRule {
        origin: Point::new(
            Twip(-box_metrics.indent_start.raw()),
            Twip(-(2 * box_metrics.space_before.raw() + band.raw() + thickness.raw()) / 2),
        ),
        size: Size::new(
            crate::docs::layout::compose::FOOTNOTE_SEPARATOR_LENGTH.min(width),
            thickness,
        ),
        color: [0, 0, 0, 255],
    });
    box_metrics.space_before = box_metrics.space_before + band;
}

fn block_node_id(block: &BlockNode) -> NodeId {
    match block {
        BlockNode::Paragraph(paragraph) => paragraph.id,
        BlockNode::Table(table) => table.id,
        BlockNode::Sdt(sdt) => sdt.id,
        BlockNode::AltChunk(chunk) => chunk.id,
    }
}

fn advance_hidden_structure(
    block: &BlockNode,
    effective: Option<&ParagraphProperties>,
    ctx: &mut FlowCtx<'_>,
) {
    match block {
        BlockNode::Paragraph(paragraph) => {
            let reference = match effective {
                Some(effective) => effective.numbering,
                None => {
                    ctx.cascade
                        .resolve_paragraph(paragraph.properties.get())
                        .numbering
                }
            };
            if let Some(reference) = reference {
                let _ = ctx.numbering.resolve(ctx.definitions, &reference);
            }
        }
        BlockNode::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for nested in &cell.blocks {
                        advance_hidden_structure(nested, None, ctx);
                    }
                }
            }
        }
        BlockNode::Sdt(sdt) => {
            for nested in &sdt.blocks {
                advance_hidden_structure(nested, None, ctx);
            }
        }
        BlockNode::AltChunk(_) => {}
    }
}

fn flow_paragraph_with_carries(
    paragraph: &Paragraph,
    shaper: &dyn LineShaper,
    width: Twip,
    ctx: &mut FlowCtx,
    active_carries: &mut Vec<ParagraphFloatExclusion>,
) -> BlockFragment {
    let leading: Vec<ParagraphFloatExclusion> = active_carries
        .iter()
        .filter(|carry| carry.height.raw() > 0)
        .copied()
        .collect();
    let fragment = flow_paragraph(paragraph, shaper, width, ctx, &leading, false);
    let consumed = fragment.height();
    decrement_wrap_carries(active_carries, consumed);
    for float in paragraph_wrap_carries(paragraph, width) {
        let remaining = Twip((float.height.raw() - consumed.raw()).max(0));
        if remaining.raw() > 0 {
            active_carries.push(ParagraphFloatExclusion {
                side: float.side,
                width: float.width,
                top: Twip((float.top.raw() - consumed.raw()).max(0)),
                height: remaining,
            });
        }
    }
    fragment
}

fn decrement_wrap_carries(active_carries: &mut Vec<ParagraphFloatExclusion>, consumed: Twip) {
    for carry in active_carries.iter_mut() {
        carry.top = Twip((carry.top.raw() - consumed.raw()).max(0));
        carry.height = Twip((carry.height.raw() - consumed.raw()).max(0));
    }
    active_carries.retain(|carry| carry.height.raw() > 0);
}

fn flow_paragraph(
    paragraph: &Paragraph,
    shaper: &dyn LineShaper,
    width: Twip,
    ctx: &mut FlowCtx,
    leading_exclusions: &[ParagraphFloatExclusion],
    natural_line_height: bool,
) -> BlockFragment {
    ctx.para_style = ctx.cascade.paragraph_style(&paragraph.properties);
    let mut props = ctx
        .cascade
        .resolve_paragraph_in_table(&paragraph.properties, ctx.table_style.as_ref());
    if natural_line_height && let Some(spacing) = props.spacing.as_mut() {
        spacing.line_rule = None;
        spacing.line_twips = None;
        spacing.line_percent = None;
    }
    let mut items = Vec::new();
    collect_items(&paragraph.inlines, &mut items, shaper, width, ctx);
    prepend_paragraph_float_exclusions(paragraph.id, &mut items, ctx);
    prepend_explicit_float_exclusions(leading_exclusions, &mut items);
    normalize_float_barriers(&mut items);
    let range = ModelRange::new(
        ModelPos::new(paragraph.id, 0),
        ModelPos::new(paragraph.id, 0),
    );
    let (constraints, marker) = prepare_list_marker(paragraph.id, &mut props, width, ctx, shaper);
    let mut lines = shape_paragraph_items(
        shaper,
        &items,
        &props.tabs,
        ctx.default_tab,
        constraints,
        range,
    );
    if let Some(marker) = marker {
        marker.inject(&mut lines, range);
    }
    ensure_nonempty_paragraph(&mut lines, &props, ctx, shaper, width, range);
    apply_section_break(&mut lines, &paragraph.properties, ctx);
    BlockFragment::Paragraph {
        id: paragraph.id,
        lines,
        box_metrics: box_metrics(&props),
        break_control: paragraph_break_control(&props, &paragraph.inlines),
        decor: paragraph_decor(&props, width),
    }
}

fn contains_drop_cap_pair(blocks: &[BlockNode], cascade: &StyleCascade<'_>) -> bool {
    blocks.windows(2).any(|pair| {
        let (BlockNode::Paragraph(drop_cap), BlockNode::Paragraph(_)) = (&pair[0], &pair[1]) else {
            return false;
        };
        effective_drop_cap_frame(drop_cap, cascade, None).is_some_and(supports_drop_cap_layout)
            && is_single_character_drop_cap(drop_cap)
    })
}

fn effective_drop_cap_frame(
    paragraph: &Paragraph,
    cascade: &StyleCascade<'_>,
    table_style: Option<&TableStyleLayer>,
) -> Option<DropCapFrame> {
    cascade
        .resolve_paragraph_in_table(&paragraph.properties, table_style)
        .drop_cap_frame
}

fn is_single_character_drop_cap(paragraph: &Paragraph) -> bool {
    let text = node_plain_text(&paragraph.inlines);
    let mut chars = text.chars();
    chars.next().is_some() && chars.next().is_none()
}

fn supports_drop_cap_layout(frame: DropCapFrame) -> bool {
    matches!(frame.wrap, None | Some(FrameWrap::Around | FrameWrap::Auto))
}

fn collapse_drop_cap_fragment(
    fragment: &mut BlockFragment,
    frame: DropCapFrame,
) -> Option<ParagraphFloatExclusion> {
    let BlockFragment::Paragraph {
        lines, box_metrics, ..
    } = fragment
    else {
        return None;
    };
    let natural_height = lines.height();
    let right = lines
        .lines
        .iter()
        .flat_map(|line| &line.runs)
        .map(|run| {
            run.origin.x
                + run
                    .glyphs
                    .iter()
                    .fold(Twip::ZERO, |advance, glyph| advance + glyph.advance)
        })
        .max()
        .unwrap_or(Twip::ZERO);
    let h_space = Twip(frame.horizontal_space_twips.unwrap_or(0) as i32);
    let v_space = Twip(frame.vertical_space_twips.unwrap_or(0) as i32);
    let width = (right + h_space).max(Twip(1));
    let authored_height = Twip(i32::from(frame.lines).saturating_mul(240));
    let height = natural_height.max(authored_height) + v_space;

    for line in &mut lines.lines {
        line.height = Twip::ZERO;
        line.clip = false;
        if frame.mode == DropCapMode::Margin {
            for run in &mut line.runs {
                run.origin.x = run.origin.x - width;
            }
            for extent in &mut line.tab_extents {
                extent.start = extent.start - width;
                extent.end = extent.end - width;
            }
        }
    }
    box_metrics.space_before = Twip::ZERO;
    box_metrics.space_after = Twip::ZERO;

    (frame.mode == DropCapMode::Drop).then_some(ParagraphFloatExclusion {
        side: InlineFloatSide::Left,
        width,
        top: Twip::ZERO,
        height,
    })
}

fn flow_table<S: GalleySink + ?Sized>(
    table: &Table,
    shaper: &dyn LineShaper,
    width: Twip,
    galley: &mut S,
    ctx: &mut FlowCtx,
) {
    let merge_roles = resolve_vertical_merge_roles(table);
    let style_layers = resolve_table_style_layers(table, &ctx.cascade);
    let border_candidates = resolve_table_border_candidates(table, &style_layers);
    let props = ctx.cascade.resolve_table_properties(&table.properties);
    let indent = props.indent_twips.unwrap_or(0);
    let available = (width.raw() - indent).max(1);
    let rotated = rotated_cell_thickness(table, &merge_roles, &style_layers, shaper, ctx);
    let widths = solve_table_columns(
        table,
        &props,
        shaper,
        available,
        ctx,
        &merge_roles,
        &style_layers,
        &rotated,
    );

    let ncols = widths.len();
    let mut edges = Vec::with_capacity(ncols + 1);
    let mut x = 0;
    for w in &widths {
        edges.push(x);
        x += w.raw();
    }
    edges.push(x);
    let table_width = x;
    let edge = |col: usize| Twip(edges[col.min(edges.len() - 1)]);

    let mut rows = Vec::with_capacity(table.rows.len());
    let mut turned_entries: Vec<TurnedEntry> = Vec::new();
    for (row_index, row) in table.rows.iter().enumerate() {
        let row_spacing = effective_cell_spacing(&props, row);
        let row_origin = table_row_origin(
            row.properties.alignment.or(props.alignment),
            table.properties.tbl_bidi_visual,
            width.raw(),
            table_width,
            indent,
        );
        let mut cells = Vec::new();
        let mut cell_floors: Vec<Twip> = Vec::new();
        let mut col = row.properties.grid_before.unwrap_or(0) as usize;
        for (index, cell) in row.cells.iter().enumerate() {
            let span = cell.properties.grid_span.unwrap_or(1).max(1) as usize;
            let logical_start = edge(col);
            let logical_end = edge(col + span);
            let slot_width = Twip((logical_end.raw() - logical_start.raw()).max(1));
            let slot_x = if table.properties.tbl_bidi_visual {
                Twip(
                    row_origin
                        .raw()
                        .saturating_add(table_width.saturating_sub(logical_end.raw())),
                )
            } else {
                row_origin + logical_start
            };
            let mut cell_spacing = cell_box_spacing(row_spacing, slot_width);
            let mut borders = if row_spacing > 0 {
                resolve_separated_cell_borders(&border_candidates[row_index][index], ctx.palette)
            } else {
                resolve_cell_borders(
                    &table.rows,
                    &border_candidates,
                    row_index,
                    index,
                    &edges,
                    ctx.palette,
                )
            };
            let mut table_borders = if row_spacing > 0 {
                resolve_table_perimeter_borders(table, &style_layers, row_index, index, ctx.palette)
            } else {
                CellBorders::default()
            };
            let style_layer = &style_layers[row_index][index];
            let shading = cell_shading_rgba(table, cell, style_layer, ctx.palette);
            let mut margins = cell_content_margins(&cell.properties, style_layer, &props);
            if table.properties.tbl_bidi_visual {
                std::mem::swap(&mut cell_spacing.start, &mut cell_spacing.end);
            }
            let cell_x = slot_x + cell_spacing.start;
            let cell_width = Twip(
                slot_width
                    .raw()
                    .saturating_sub(cell_spacing.start.raw())
                    .saturating_sub(cell_spacing.end.raw())
                    .max(1),
            );
            if table.properties.tbl_bidi_visual {
                mirror_cell_geometry(&mut margins, &mut borders, &mut table_borders, cell_width);
            }
            let border_reserve =
                CellBorderReserve::resolve(&borders, row_index + 1 == table.rows.len());
            let inner_width = Twip(
                (cell_width.raw()
                    - margins.start.raw()
                    - margins.end.raw()
                    - border_reserve.horizontal().raw())
                .max(1),
            );
            let merge_role = merge_roles[row_index][index];
            let continuation = matches!(merge_role, VerticalMergeRole::Continue);
            let rotation = match cell_turn(&cell.properties) {
                Some(turn) if !continuation => Some(CellRotation {
                    turn,
                    length: rotated_natural_length(table, cell, style_layer, shaper, ctx),
                }),
                _ => None,
            };
            if rotation.is_some() {
                turned_entries.push(TurnedEntry {
                    row: row_index,
                    cell: index,
                    numbering: ctx.numbering.clone(),
                });
            }
            let (blocks, cell_float_floor) = if continuation {
                (Vec::new(), Twip::ZERO)
            } else {
                let measure = rotation.map_or(inner_width, |rotation| rotation.length);
                let (blocks, floor) =
                    flow_cell_content(table, cell, style_layer, shaper, measure, ctx);
                let floor = if rotation.is_some() {
                    Twip::ZERO
                } else {
                    floor
                };
                (blocks, floor)
            };
            cell_floors.push(cell_float_floor);
            cells.push(CellFragment {
                id: cell.id,
                grid_span: span as u32,
                x: cell_x,
                width: cell_width,
                cell_spacing,
                blocks,
                margins,
                vertical_alignment: cell_vertical_alignment(&cell.properties),
                vertical_merge: if matches!(merge_role, VerticalMergeRole::Continue) {
                    CellVerticalMerge::Continue
                } else {
                    CellVerticalMerge::None
                },
                border_reserve,
                borders,
                table_borders,
                shading,
                rotation,
            });
            col += span;
        }
        let content_h = cells
            .iter()
            .enumerate()
            .filter(|(index, _)| match merge_roles[row_index][*index] {
                VerticalMergeRole::Continue => false,
                VerticalMergeRole::Restart { end_row, .. } => end_row == row_index,
                VerticalMergeRole::None => true,
            })
            .map(|(index, cell)| {
                let float_pad = cell_floors[index]
                    .raw()
                    .saturating_sub(cell.content_height().raw())
                    .max(0);
                Twip(cell.occupied_height().raw() + float_pad)
            })
            .max()
            .unwrap_or(Twip::ZERO);
        let (height, clip) = resolve_row_height(&row.properties, content_h);
        for cell in &mut cells {
            clamp_vertical_cell_spacing(&mut cell.cell_spacing, height);
        }
        let has_rotated = cells.iter().any(|cell| cell.rotation.is_some());
        rows.push(FlowedTableRow {
            id: row.id,
            cells,
            height,
            can_split: !row.properties.cant_split && !has_rotated,
            header: row.properties.header,
            clip,
            exact: row_has_exact_height(&row.properties),
            merge_keep_next: false,
        });
    }

    resolve_vertical_merge_geometry(&merge_roles, &mut rows);
    relayout_rotated_cells(table, &style_layers, &mut rows, turned_entries, shaper, ctx);
    for row in rows {
        galley.push(BlockFragment::TableRow {
            id: row.id,
            table: table.id,
            cells: row.cells,
            height: row.height,
            can_split: row.can_split,
            header: row.header,
            merge_keep_next: row.merge_keep_next,
            clip: row.clip,
        });
    }
}

fn cell_turn(properties: &crate::docs::model::v1::TableCellProperties) -> Option<CellTurn> {
    match properties.text_direction {
        Some(TextDirection::TbRl) => Some(CellTurn::Down),
        Some(TextDirection::BtLr) => Some(CellTurn::Up),
        Some(TextDirection::LrTb) | None => None,
    }
}

const ROTATED_CELL_MAX_LENGTH: i32 = 12_960;

const ROTATED_CELL_LENGTH_SLACK: i32 = 20;

fn rotated_natural_length(
    table: &Table,
    cell: &crate::docs::model::v1::TableCell,
    style_layer: &TableStyleLayer,
    shaper: &dyn LineShaper,
    ctx: &FlowCtx,
) -> Twip {
    let table_style = table.properties.style_ref.is_some().then_some(style_layer);
    let (_, natural) = block_intrinsic(&cell.blocks, shaper, ctx, table_style);
    Twip(
        natural
            .saturating_add(ROTATED_CELL_LENGTH_SLACK)
            .clamp(1, ROTATED_CELL_MAX_LENGTH),
    )
}

fn flow_cell_content(
    table: &Table,
    cell: &crate::docs::model::v1::TableCell,
    style_layer: &TableStyleLayer,
    shaper: &dyn LineShaper,
    width: Twip,
    ctx: &mut FlowCtx,
) -> (Vec<BlockFragment>, Twip) {
    let outer_table_style = std::mem::replace(
        &mut ctx.table_style,
        table
            .properties
            .style_ref
            .is_some()
            .then(|| style_layer.clone()),
    );
    let outer_table_depth = ctx.table_depth;
    ctx.table_depth = ctx.table_depth.saturating_add(1);
    let flowed = flow_blocks(&cell.blocks, shaper, width, ctx);
    ctx.table_depth = outer_table_depth;
    ctx.table_style = outer_table_style;
    flowed
}

fn relayout_rotated_cells(
    table: &Table,
    style_layers: &[Vec<TableStyleLayer>],
    rows: &mut [FlowedTableRow],
    entries: Vec<TurnedEntry>,
    shaper: &dyn LineShaper,
    ctx: &mut FlowCtx,
) {
    for entry in entries {
        let Some(row) = rows.get_mut(entry.row) else {
            continue;
        };
        let row_height = row.height;
        let Some(fragment) = row.cells.get_mut(entry.cell) else {
            continue;
        };
        let Some(rotation) = fragment.rotation else {
            continue;
        };
        let along = fragment.box_height(row_height).raw()
            - fragment.border_reserve.top.raw()
            - fragment.margins.top.raw()
            - fragment.margins.bottom.raw()
            - fragment.border_reserve.bottom.raw();
        let length = Twip(along.max(1));
        if length == rotation.length {
            continue;
        }
        let (Some(cell), Some(layer)) = (
            table.rows[entry.row].cells.get(entry.cell),
            style_layers[entry.row].get(entry.cell),
        ) else {
            continue;
        };
        let after = std::mem::replace(&mut ctx.numbering, entry.numbering);
        let (blocks, _) = flow_cell_content(table, cell, layer, shaper, length, ctx);
        ctx.numbering = after;
        fragment.blocks = blocks;
        fragment.rotation = Some(CellRotation { length, ..rotation });
    }
}

struct TurnedEntry {
    row: usize,
    cell: usize,
    numbering: NumberingState,
}

fn rotated_cell_thickness(
    table: &Table,
    merge_roles: &[Vec<VerticalMergeRole>],
    style_layers: &[Vec<TableStyleLayer>],
    shaper: &dyn LineShaper,
    ctx: &mut FlowCtx,
) -> Vec<Vec<Option<i32>>> {
    let any = table.rows.iter().any(|row| {
        row.cells
            .iter()
            .any(|cell| cell_turn(&cell.properties).is_some())
    });
    if !any {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(table.rows.len());
    for (row_index, row) in table.rows.iter().enumerate() {
        let mut demands = Vec::with_capacity(row.cells.len());
        for (index, cell) in row.cells.iter().enumerate() {
            let continuation = matches!(merge_roles[row_index][index], VerticalMergeRole::Continue);
            if continuation || cell_turn(&cell.properties).is_none() {
                demands.push(None);
                continue;
            }
            let layer = &style_layers[row_index][index];
            let length = rotated_natural_length(table, cell, layer, shaper, ctx);
            let real = std::mem::take(&mut ctx.numbering);
            let (blocks, _) = flow_cell_content(table, cell, layer, shaper, length, ctx);
            ctx.numbering = real;
            let thickness: i32 = blocks.iter().map(|block| block.height().raw()).sum();
            demands.push(Some(thickness.max(1)));
        }
        out.push(demands);
    }
    out
}

fn table_row_origin(
    alignment: Option<Alignment>,
    bidi_visual: bool,
    containing_width: i32,
    table_width: i32,
    indent: i32,
) -> Twip {
    let remaining = containing_width.saturating_sub(table_width);
    match alignment.unwrap_or(Alignment::Start) {
        Alignment::Center => Twip(remaining / 2),
        Alignment::End if !bidi_visual => Twip(remaining),
        Alignment::End => Twip::ZERO,
        Alignment::Start | Alignment::Justify if !bidi_visual => Twip(indent),
        Alignment::Start | Alignment::Justify => Twip(remaining.saturating_sub(indent)),
    }
}

fn effective_cell_spacing(table: &TableProperties, row: &TableRow) -> i32 {
    row.properties
        .cell_spacing_twips
        .or(table.cell_spacing_twips)
        .unwrap_or(0)
        .max(0)
}

fn cell_box_spacing(spacing: i32, slot_width: Twip) -> CellBoxSpacing {
    let spacing = spacing.max(0);
    let mut start = spacing / 2;
    let mut end = spacing - start;
    let available_gap = slot_width.raw().saturating_sub(1).max(0);
    if start.saturating_add(end) > available_gap {
        start = start.min(available_gap / 2);
        end = available_gap - start;
    }
    CellBoxSpacing {
        top: Twip(spacing / 2),
        start: Twip(start),
        bottom: Twip(spacing - spacing / 2),
        end: Twip(end),
    }
}

fn clamp_vertical_cell_spacing(spacing: &mut CellBoxSpacing, row_height: Twip) {
    let available_gap = row_height.raw().saturating_sub(1).max(0);
    if spacing.top.raw().saturating_add(spacing.bottom.raw()) > available_gap {
        let top = spacing.top.raw().min(available_gap / 2);
        spacing.top = Twip(top);
        spacing.bottom = Twip(available_gap - top);
    }
}

fn mirror_cell_geometry(
    margins: &mut CellContentMargins,
    borders: &mut CellBorders,
    table_borders: &mut CellBorders,
    width: Twip,
) {
    std::mem::swap(&mut margins.start, &mut margins.end);
    std::mem::swap(&mut borders.start, &mut borders.end);
    std::mem::swap(&mut table_borders.start, &mut table_borders.end);
    for segments in [&mut borders.top_segments, &mut borders.bottom_segments] {
        for segment in segments.iter_mut() {
            segment.offset = Twip(
                width
                    .raw()
                    .saturating_sub(segment.offset.raw())
                    .saturating_sub(segment.length.raw())
                    .max(0),
            );
        }
        segments.reverse();
    }
}

pub(crate) fn cell_shading_rgba(
    table: &Table,
    cell: &crate::docs::model::v1::TableCell,
    style_layer: &TableStyleLayer,
    palette: Option<&ResolvedPalette>,
) -> Option<[u8; 4]> {
    if cell.properties.shading.fill_none {
        return None;
    }
    shading_rgba(&cell.properties.shading, palette)
        .or_else(|| style_layer.shading.map(|c| [c.r, c.g, c.b, 255]))
        .or_else(|| {
            (!table.properties.shading.fill_none)
                .then(|| shading_rgba(&table.properties.shading, palette))
                .flatten()
        })
}

pub(crate) fn resolve_table_style_layers(
    table: &Table,
    cascade: &StyleCascade<'_>,
) -> Vec<Vec<TableStyleLayer>> {
    let props = cascade.resolve_table_properties(&table.properties);
    let row_count = table.rows.len();
    table
        .rows
        .iter()
        .enumerate()
        .map(|(row_index, row)| {
            let cell_count = row.cells.len();
            row.cells
                .iter()
                .enumerate()
                .map(|(cell_index, cell)| {
                    let authored = union_cnf(
                        row.properties.conditional_format.unwrap_or_default(),
                        cell.properties.conditional_format.unwrap_or_default(),
                    );
                    let position = TablePosition {
                        row: row_index,
                        rows: row_count,
                        column: cell_index,
                        columns: cell_count,
                    };
                    let cnf = union_cnf(authored, positional_cnf(&props, position));
                    cascade.table_style_layer(
                        table.properties.style_ref,
                        table.properties.look,
                        cnf,
                    )
                })
                .collect()
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TablePosition {
    pub(crate) row: usize,
    pub(crate) rows: usize,
    pub(crate) column: usize,
    pub(crate) columns: usize,
}

pub(crate) fn positional_cnf(props: &TableProperties, at: TablePosition) -> CnfStyle {
    let look = props.look;
    let first_row = at.row == 0;
    let last_row = at.rows > 0 && at.row + 1 == at.rows;
    let first_column = at.column == 0;
    let last_column = at.columns > 0 && at.column + 1 == at.columns;
    let band = |index: usize, skip_first: bool, excluded: bool, size: Option<u32>| {
        if excluded || (skip_first && index == 0) {
            return (false, false);
        }
        let size = size.unwrap_or(1).max(1) as usize;
        let ordinal = (index - usize::from(skip_first)) / size;
        (ordinal.is_multiple_of(2), !ordinal.is_multiple_of(2))
    };
    let (odd_h_band, even_h_band) = band(
        at.row,
        look.first_row,
        look.last_row && last_row,
        props.row_band_size,
    );
    let (odd_v_band, even_v_band) = band(
        at.column,
        look.first_column,
        look.last_column && last_column,
        props.col_band_size,
    );
    CnfStyle {
        first_row,
        last_row,
        first_column,
        last_column,
        odd_v_band,
        even_v_band,
        odd_h_band,
        even_h_band,
        first_row_first_column: first_row && first_column,
        first_row_last_column: first_row && last_column,
        last_row_first_column: last_row && first_column,
        last_row_last_column: last_row && last_column,
    }
}

pub(crate) fn resolve_table_border_candidates(
    table: &Table,
    layers: &[Vec<TableStyleLayer>],
) -> Vec<Vec<TableBorders>> {
    table
        .rows
        .iter()
        .enumerate()
        .map(|(row_index, row)| {
            row.cells
                .iter()
                .enumerate()
                .map(|(cell_index, cell)| {
                    let layer = &layers[row_index][cell_index];
                    let table_borders = effective_table_borders(table, layer);

                    let mut cell_borders = layer.cell_borders.clone();
                    overlay_table_borders(&mut cell_borders, &cell.properties.borders);

                    let first = cell_index == 0;
                    let last = cell_index + 1 == row.cells.len();
                    let top = row_index == 0;
                    let bottom = row_index + 1 == table.rows.len();
                    TableBorders {
                        top: effective_border(
                            cell_borders.top.as_ref(),
                            if top {
                                table_borders.top.as_ref()
                            } else {
                                table_borders.inside_h.as_ref()
                            },
                        )
                        .cloned(),
                        start: effective_border(
                            cell_borders.start.as_ref(),
                            if first {
                                table_borders.start.as_ref()
                            } else {
                                table_borders.inside_v.as_ref()
                            },
                        )
                        .cloned(),
                        bottom: effective_border(
                            cell_borders.bottom.as_ref(),
                            if bottom {
                                table_borders.bottom.as_ref()
                            } else {
                                table_borders.inside_h.as_ref()
                            },
                        )
                        .cloned(),
                        end: effective_border(
                            cell_borders.end.as_ref(),
                            if last {
                                table_borders.end.as_ref()
                            } else {
                                table_borders.inside_v.as_ref()
                            },
                        )
                        .cloned(),
                        inside_h: None,
                        inside_v: None,
                    }
                })
                .collect()
        })
        .collect()
}

fn effective_table_borders(table: &Table, layer: &TableStyleLayer) -> TableBorders {
    let mut borders = layer.table_borders.clone();
    overlay_table_borders(&mut borders, &table.properties.borders);
    borders
}

fn resolve_table_perimeter_borders(
    table: &Table,
    layers: &[Vec<TableStyleLayer>],
    row_index: usize,
    cell_index: usize,
    palette: Option<&ResolvedPalette>,
) -> CellBorders {
    let row = &table.rows[row_index];
    let borders = effective_table_borders(table, &layers[row_index][cell_index]);
    CellBorders {
        top: (row_index == 0)
            .then(|| resolve_edge(&[borders.top.as_ref()], palette))
            .flatten(),
        start: (cell_index == 0)
            .then(|| resolve_edge(&[borders.start.as_ref()], palette))
            .flatten(),
        bottom: (row_index + 1 == table.rows.len())
            .then(|| resolve_edge(&[borders.bottom.as_ref()], palette))
            .flatten(),
        end: (cell_index + 1 == row.cells.len())
            .then(|| resolve_edge(&[borders.end.as_ref()], palette))
            .flatten(),
        top_segments: Vec::new(),
        bottom_segments: Vec::new(),
    }
}

struct FlowedTableRow {
    id: NodeId,
    cells: Vec<CellFragment>,
    height: Twip,
    can_split: bool,
    header: bool,
    clip: bool,
    exact: bool,
    merge_keep_next: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum VerticalMergeRole {
    #[default]
    None,
    Restart {
        end_row: usize,
        end_cell: usize,
    },
    Continue,
}

fn resolve_vertical_merge_roles(table: &Table) -> Vec<Vec<VerticalMergeRole>> {
    let grid = TableGridMap::build(table);
    let mut roles: Vec<Vec<VerticalMergeRole>> = table
        .rows
        .iter()
        .map(|row| vec![VerticalMergeRole::None; row.cells.len()])
        .collect();
    for (row_index, row_roles) in roles.iter_mut().enumerate() {
        for (cell_index, role) in row_roles.iter_mut().enumerate() {
            let Some(slot) = grid.cell(row_index, cell_index) else {
                continue;
            };
            if slot.continuation {
                *role = VerticalMergeRole::Continue;
            }
        }
    }
    for region in grid.regions() {
        if !region.restart {
            continue;
        }
        let end_cell = grid
            .cell_at(region.last_row, region.first_column)
            .map_or(region.anchor_cell, |slot| slot.cell);
        roles[region.first_row][region.anchor_cell] = VerticalMergeRole::Restart {
            end_row: region.last_row,
            end_cell,
        };
    }
    roles
}

fn resolve_vertical_merge_geometry(roles: &[Vec<VerticalMergeRole>], rows: &mut [FlowedTableRow]) {
    for (row_index, row_roles) in roles.iter().enumerate() {
        for (cell_index, role) in row_roles.iter().copied().enumerate() {
            let VerticalMergeRole::Restart { end_row, end_cell } = role else {
                continue;
            };
            if end_row == row_index {
                continue;
            }

            let origin_cell = &rows[row_index].cells[cell_index];
            let closing_spacing_bottom = rows[end_row].cells[end_cell].cell_spacing.bottom.raw();
            let required = origin_cell
                .occupied_height()
                .raw()
                .saturating_sub(origin_cell.cell_spacing.bottom.raw())
                .saturating_add(closing_spacing_bottom);
            let current: i32 = rows[row_index..=end_row]
                .iter()
                .map(|row| row.height.raw())
                .sum();
            if required > current {
                if let Some(row) = rows[row_index..=end_row].iter_mut().find(|row| !row.exact) {
                    row.height = Twip(row.height.raw().saturating_add(required - current));
                } else {
                    rows[row_index].clip = true;
                }
            }

            for row in &mut rows[row_index..end_row] {
                row.merge_keep_next = true;
            }
            let header = rows[row_index].header;
            if rows[row_index..=end_row]
                .iter()
                .any(|row| row.header != header)
            {
                for row in &mut rows[row_index..=end_row] {
                    row.header = false;
                }
            }
        }
    }

    for (row_index, row_roles) in roles.iter().enumerate() {
        for (cell_index, role) in row_roles.iter().copied().enumerate() {
            let VerticalMergeRole::Restart { end_row, end_cell } = role else {
                continue;
            };
            if end_row == row_index {
                continue;
            }
            let merged_height = Twip(
                rows[row_index..=end_row]
                    .iter()
                    .map(|row| row.height.raw())
                    .sum(),
            );
            let (closing_bottom, closing_bottom_segments, table_bottom, closing_spacing_bottom) = {
                let closing = &rows[end_row].cells[end_cell].borders;
                let closing_cell = &rows[end_row].cells[end_cell];
                (
                    closing.bottom,
                    closing.bottom_segments.clone(),
                    closing_cell.table_borders.bottom,
                    closing_cell.cell_spacing.bottom,
                )
            };
            let origin = &mut rows[row_index].cells[cell_index];
            origin.vertical_merge = CellVerticalMerge::Restart {
                height: merged_height,
            };
            origin.borders.bottom = closing_bottom;
            origin.borders.bottom_segments = closing_bottom_segments;
            origin.table_borders.bottom = table_bottom;
            origin.cell_spacing.bottom = closing_spacing_bottom;
        }
    }
}

fn row_has_exact_height(props: &TableRowProperties) -> bool {
    props.height.value_twips.is_some() && matches!(props.height.rule, Some(HeightRule::Exact))
}

const DEFAULT_CELL_MARGIN_LR: i32 = 108;

pub(crate) fn resolve_cell_margins(
    cell: &crate::docs::model::v1::CellMargins,
    table: &crate::docs::model::v1::CellMargins,
) -> CellContentMargins {
    let pick =
        |c: Option<i32>, t: Option<i32>, default: i32| Twip(c.or(t).unwrap_or(default).max(0));
    CellContentMargins {
        top: pick(cell.top_twips, table.top_twips, 0),
        start: pick(cell.start_twips, table.start_twips, DEFAULT_CELL_MARGIN_LR),
        bottom: pick(cell.bottom_twips, table.bottom_twips, 0),
        end: pick(cell.end_twips, table.end_twips, DEFAULT_CELL_MARGIN_LR),
    }
}

pub(crate) fn cell_content_margins(
    cell: &crate::docs::model::v1::TableCellProperties,
    layer: &TableStyleLayer,
    table: &TableProperties,
) -> CellContentMargins {
    let mut margins = layer.cell_margins;
    overlay_cell_margins(&mut margins, &cell.margins);
    resolve_cell_margins(&margins, &table.cell_margins)
}

fn cell_vertical_alignment(props: &crate::docs::model::v1::TableCellProperties) -> CellVAlign {
    match props.vertical_alignment {
        Some(crate::docs::model::v1::CellVerticalAlignment::Center) => CellVAlign::Center,
        Some(crate::docs::model::v1::CellVerticalAlignment::Bottom) => CellVAlign::Bottom,
        Some(crate::docs::model::v1::CellVerticalAlignment::Top) | None => CellVAlign::Top,
    }
}

fn resolve_row_height(props: &TableRowProperties, content: Twip) -> (Twip, bool) {
    let val = props.height.value_twips.map_or(0, |v| v as i32);
    match props.height.rule {
        Some(HeightRule::Exact) if props.height.value_twips.is_some() => {
            (Twip(val), content.raw() > val)
        }
        _ => (Twip(content.raw().max(val)), false),
    }
}

#[derive(Clone, Copy, Debug)]
struct ColumnConstraint {
    grid: Option<i32>,
    min: i32,
    preferred: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WidthSpec {
    Auto,
    Dxa(i32),
    #[allow(dead_code)]
    Pct(u32),
}

fn hash_decoration<H: std::hash::Hasher>(
    decoration: &crate::docs::layout::text::Decoration,
    hasher: &mut H,
) {
    let crate::docs::layout::text::Decoration {
        underline,
        underline_style,
        underline_color,
        strikethrough,
        double_strike,
        emphasis,
        border,
        effects,
        kerning_half_points,
        ligatures,
    } = decoration;
    effects.hash(hasher);
    kerning_half_points.hash(hasher);
    ligatures.hash(hasher);
    underline.hash(hasher);
    (*underline_style as u8).hash(hasher);
    underline_color.hash(hasher);
    strikethrough.hash(hasher);
    double_strike.hash(hasher);
    emphasis.map(|mark| mark as u8).hash(hasher);
    border
        .map(|edge| (edge.color, edge.width.raw(), edge.pattern as u8))
        .hash(hasher);
}

fn table_column_count(table: &Table) -> usize {
    TableGridMap::build(table)
        .column_count()
        .clamp(1, MAX_TABLE_COLUMNS)
}

const MAX_TABLE_COLUMNS: usize = 1024;

use crate::docs::model::v1::TextDirection;

fn cell_no_wrap_applies(properties: &crate::docs::model::v1::TableCellProperties) -> bool {
    properties.no_wrap
        && !matches!(
            properties.text_direction,
            Some(TextDirection::TbRl | TextDirection::BtLr)
        )
        && properties
            .width
            .is_none_or(|width| width.dxa_twips().is_none())
}

#[allow(clippy::too_many_arguments)]
fn solve_table_columns(
    table: &Table,
    props: &TableProperties,
    shaper: &dyn LineShaper,
    available: i32,
    ctx: &FlowCtx,
    merge_roles: &[Vec<VerticalMergeRole>],
    style_layers: &[Vec<TableStyleLayer>],
    rotated: &[Vec<Option<i32>>],
) -> Vec<Twip> {
    let ncols = table_column_count(table);

    let mut cols: Vec<ColumnConstraint> = (0..ncols)
        .map(|i| ColumnConstraint {
            grid: table.grid.get(i).and_then(|g| g.width_twips),
            min: 0,
            preferred: 0,
        })
        .collect();

    for (row_index, row) in table.rows.iter().enumerate() {
        let mut col = row.properties.grid_before.unwrap_or(0) as usize;
        for (cell_index, cell) in row.cells.iter().enumerate() {
            let span = cell.properties.grid_span.unwrap_or(1).max(1) as usize;
            if !matches!(
                merge_roles[row_index][cell_index],
                VerticalMergeRole::Continue
            ) {
                let table_style = table
                    .properties
                    .style_ref
                    .is_some()
                    .then_some(&style_layers[row_index][cell_index]);
                let turned = rotated
                    .get(row_index)
                    .and_then(|row| row.get(cell_index))
                    .copied()
                    .flatten();
                let (cmin, cmax) = match turned {
                    Some(thickness) => (thickness, thickness),
                    None => block_intrinsic(&cell.blocks, shaper, ctx, table_style),
                };
                let cell_pref = cell
                    .properties
                    .width
                    .and_then(|width| width.dxa_twips())
                    .unwrap_or(0);
                let cpref = cmax.max(cell_pref);
                let cmin = if cell_no_wrap_applies(&cell.properties) {
                    let margins = cell_content_margins(
                        &cell.properties,
                        &style_layers[row_index][cell_index],
                        props,
                    );
                    cmin.max(cpref.saturating_add(margins.start.raw() + margins.end.raw()))
                } else {
                    cmin
                };
                let per_min = div_ceil(cmin, span as i32);
                let per_pref = div_ceil(cpref, span as i32);
                for c in cols.iter_mut().skip(col).take(span) {
                    c.min = c.min.max(per_min);
                    c.preferred = c.preferred.max(per_pref);
                }
            }
            col += span;
        }
    }
    for c in &mut cols {
        if let Some(g) = c.grid {
            c.preferred = c.preferred.max(g);
        }
        c.preferred = c.preferred.max(c.min);
    }

    let spec = table
        .properties
        .width
        .and_then(|width| width.dxa_twips())
        .map_or(WidthSpec::Auto, WidthSpec::Dxa);
    let layout = match props.layout {
        Some(TableLayout::Fixed) => TableLayout::Fixed,
        _ => TableLayout::Autofit,
    };
    let fit = if ctx.table_depth > 0 {
        ctx.fit.without_scroll()
    } else {
        ctx.fit
    };
    solve_column_widths(&cols, spec, available, layout, fit)
        .into_iter()
        .map(Twip)
        .collect()
}

fn solve_column_widths(
    cols: &[ColumnConstraint],
    spec: WidthSpec,
    available: i32,
    layout: TableLayout,
    fit: MeasureFit,
) -> Vec<i32> {
    let n = cols.len();
    if n == 0 {
        return Vec::new();
    }
    let available = available.max(1);
    let grid_sum: i32 = cols.iter().map(|c| c.grid.unwrap_or(0)).sum();
    let pref_sum: i32 = cols.iter().map(|c| c.preferred.max(1)).sum();
    let min_sum: i32 = cols.iter().map(|c| c.min.max(1)).sum();

    let target = match spec {
        WidthSpec::Dxa(v) => v.max(1),
        WidthSpec::Pct(p) => ((i64::from(available) * i64::from(p)) / 5000).max(1) as i32,
        WidthSpec::Auto => match layout {
            TableLayout::Fixed if grid_sum > 0 => grid_sum,
            TableLayout::Fixed => available,
            TableLayout::Autofit => pref_sum.clamp(min_sum, available.max(min_sum)),
        },
    };
    let target = match fit {
        MeasureFit::Bleed | MeasureFit::Scroll => target,
        MeasureFit::Fit => target.min(available),
    };

    let base: Vec<i32> = match layout {
        TableLayout::Fixed => {
            let undeclared = cols.iter().filter(|c| c.grid.is_none()).count();
            let each = if undeclared > 0 {
                ((available - grid_sum).max(0) / undeclared as i32).max(1)
            } else {
                0
            };
            cols.iter().map(|c| c.grid.unwrap_or(each).max(1)).collect()
        }
        TableLayout::Autofit => cols.iter().map(|c| c.preferred.max(1)).collect(),
    };
    let mins: Vec<i32> = cols.iter().map(|c| c.min.max(1)).collect();
    distribute_width(base, &mins, target)
}

fn distribute_width(base: Vec<i32>, mins: &[i32], target: i32) -> Vec<i32> {
    let n = base.len();
    let sum: i32 = base.iter().sum();
    let mut out = base.clone();
    if n == 0 || sum == target {
        for v in &mut out {
            *v = (*v).max(1);
        }
        return out;
    }
    if sum < target {
        let extra = target - sum;
        let wsum: i64 = base.iter().map(|&b| i64::from(b.max(1))).sum();
        let mut given = 0;
        for i in 0..n {
            let add = if i == n - 1 {
                extra - given
            } else {
                ((i64::from(extra) * i64::from(base[i].max(1))) / wsum) as i32
            };
            out[i] += add;
            given += add;
        }
    } else {
        let deficit = sum - target;
        let slack: Vec<i32> = (0..n).map(|i| (base[i] - mins[i]).max(0)).collect();
        let slack_sum: i64 = slack.iter().map(|&s| i64::from(s)).sum();
        if slack_sum >= i64::from(deficit) && slack_sum > 0 {
            let last = (0..n).rev().find(|&i| slack[i] > 0).unwrap();
            let mut taken = 0;
            for i in 0..n {
                if slack[i] == 0 {
                    continue;
                }
                let sub = if i == last {
                    deficit - taken
                } else {
                    ((i64::from(deficit) * i64::from(slack[i])) / slack_sum) as i32
                };
                out[i] -= sub;
                taken += sub;
            }
        } else {
            let wsum: i64 = base.iter().map(|&b| i64::from(b.max(1))).sum();
            let mut taken = 0;
            for i in 0..n {
                let sub = if i == n - 1 {
                    deficit - taken
                } else {
                    ((i64::from(deficit) * i64::from(base[i].max(1))) / wsum) as i32
                };
                out[i] -= sub;
                taken += sub;
            }
        }
    }
    for v in &mut out {
        *v = (*v).max(1);
    }
    out
}

fn div_ceil(a: i32, b: i32) -> i32 {
    (a + b - 1) / b
}

fn block_intrinsic(
    blocks: &[BlockNode],
    shaper: &dyn LineShaper,
    ctx: &FlowCtx,
    table_style: Option<&TableStyleLayer>,
) -> (i32, i32) {
    let mut scratch = FontResolutionReport::new();
    let mut mctx = FlowCtx {
        fit: MeasureFit::Bleed,
        review_view: ReviewView::Editing,
        resolver: ctx.resolver,
        scheme: ctx.scheme,
        declared_fonts: ctx.declared_fonts,
        report: &mut scratch,
        default_tab: ctx.default_tab,
        media: ctx.media,
        palette: ctx.palette,
        cascade: ctx.cascade,
        para_style: ctx.para_style,
        table_style: table_style.cloned(),
        sections: &[],
        definitions: ctx.definitions,
        numbering: NumberingState::default(),
        folds: &FoldSet::EMPTY,
        suppress_above_level: None,
        resume_snapshot: None,
        text_scale: ctx.text_scale,
        line_spacing_reduction: ctx.line_spacing_reduction,
        line_grid: ctx.line_grid,
        table_depth: ctx.table_depth,
        paragraph_float_exclusions: None,
        note_label: None,
        note_labels: None,
        chart_index: ChartIndex::default(),
    };
    let mut min = 0;
    let mut preferred = 0;
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                mctx.para_style = mctx.cascade.paragraph_style(&paragraph.properties);
                let props = mctx
                    .cascade
                    .resolve_paragraph_in_table(&paragraph.properties, mctx.table_style.as_ref());
                let range = ModelRange::new(
                    ModelPos::new(paragraph.id, 0),
                    ModelPos::new(paragraph.id, 0),
                );
                let mut narrow_items = Vec::new();
                collect_items_with_measure(
                    &paragraph.inlines,
                    &mut narrow_items,
                    shaper,
                    Twip(1),
                    &mut mctx,
                    Some(IntrinsicPass::Minimum),
                );
                let narrow = shape_paragraph_items(
                    shaper,
                    &narrow_items,
                    &props.tabs,
                    mctx.default_tab,
                    LineConstraints {
                        max_width: Twip(1),
                        ..LineConstraints::default()
                    },
                    range,
                );
                let mut wide_items = Vec::new();
                collect_items_with_measure(
                    &paragraph.inlines,
                    &mut wide_items,
                    shaper,
                    Twip(1_000_000),
                    &mut mctx,
                    Some(IntrinsicPass::Preferred),
                );
                let wide = shape_paragraph_items(
                    shaper,
                    &wide_items,
                    &props.tabs,
                    mctx.default_tab,
                    LineConstraints {
                        max_width: Twip(1_000_000),
                        ..LineConstraints::default()
                    },
                    range,
                );
                min = min.max(max_line_width(&narrow));
                preferred = preferred.max(max_line_width(&wide));
            }
            BlockNode::Table(table) => {
                let grid: i32 = table.grid.iter().filter_map(|c| c.width_twips).sum();
                min = min.max(grid);
                preferred = preferred.max(grid);
            }
            BlockNode::Sdt(sdt) => {
                let (m, p) = block_intrinsic(&sdt.blocks, shaper, ctx, table_style);
                min = min.max(m);
                preferred = preferred.max(p);
            }
            BlockNode::AltChunk(chunk) => {
                mctx.para_style = None;
                let run = styled_run(
                    ALT_CHUNK_PLACEHOLDER_TEXT,
                    &RunProperties::default(),
                    &mut mctx,
                );
                let range = ModelRange::new(ModelPos::new(chunk.id, 0), ModelPos::new(chunk.id, 0));
                let narrow = shaper.shape_paragraph(
                    std::slice::from_ref(&run),
                    LineConstraints {
                        max_width: Twip(1),
                        ..LineConstraints::default()
                    },
                    range,
                );
                let wide = shaper.shape_paragraph(
                    &[run],
                    LineConstraints {
                        max_width: Twip(1_000_000),
                        ..LineConstraints::default()
                    },
                    range,
                );
                min = min.max(max_line_width(&narrow));
                preferred = preferred.max(max_line_width(&wide));
            }
        }
    }
    (min, preferred)
}

fn max_line_width(layout: &crate::docs::layout::text::LineLayout) -> i32 {
    layout
        .lines
        .iter()
        .map(|line| {
            let run_edge = line
                .runs
                .iter()
                .map(|run| {
                    run.glyphs.iter().fold(run.origin.x.raw(), |edge, glyph| {
                        edge.saturating_add(glyph.advance.raw())
                    })
                })
                .max()
                .unwrap_or(0);
            let image_edge = line
                .images
                .iter()
                .map(|image| image.origin.x.raw().saturating_add(image.size.width.raw()))
                .max()
                .unwrap_or(0);
            let text_box_edge = line
                .text_boxes
                .iter()
                .map(|text_box| {
                    text_box
                        .origin
                        .x
                        .raw()
                        .saturating_add(text_box.size.width.raw())
                })
                .max()
                .unwrap_or(0);
            let rule_edge = line
                .rules
                .iter()
                .map(|rule| rule.origin.x.raw().saturating_add(rule.size.width.raw()))
                .max()
                .unwrap_or(0);
            run_edge.max(image_edge).max(text_box_edge).max(rule_edge)
        })
        .max()
        .unwrap_or(0)
}

#[allow(clippy::too_many_arguments)]
fn resolve_cell_borders(
    rows: &[TableRow],
    effective: &[Vec<TableBorders>],
    row_index: usize,
    index: usize,
    column_edges: &[i32],
    palette: Option<&ResolvedPalette>,
) -> CellBorders {
    let row = &rows[row_index].cells;
    let own = &effective[row_index][index];
    let left = index.checked_sub(1).map(|i| &effective[row_index][i]);
    let right = effective[row_index].get(index + 1);
    let before_of = |r: usize| rows[r].properties.grid_before.unwrap_or(0) as usize;
    let (start_col, end_col) = cell_column_range(row, index, before_of(row_index));

    let mut top_candidates = Vec::new();
    if let Some(above) = row_index.checked_sub(1).and_then(|i| rows.get(i)) {
        push_overlapping_edges(
            &mut top_candidates,
            &above.cells,
            before_of(row_index - 1),
            &effective[row_index - 1],
            start_col,
            end_col,
            |borders| borders.bottom.as_ref(),
        );
    }
    top_candidates.push(own.top.as_ref());

    let mut bottom_candidates = vec![own.bottom.as_ref()];
    if let Some(below) = rows.get(row_index + 1) {
        push_overlapping_edges(
            &mut bottom_candidates,
            &below.cells,
            before_of(row_index + 1),
            &effective[row_index + 1],
            start_col,
            end_col,
            |borders| borders.top.as_ref(),
        );
    }

    let own_start = own.start.as_ref();
    let left_end = left.and_then(|borders| borders.end.as_ref());
    let own_end = own.end.as_ref();
    let right_start = right.and_then(|borders| borders.start.as_ref());

    let top_segments = row_index
        .checked_sub(1)
        .and_then(|i| rows.get(i))
        .map_or_else(Vec::new, |above| {
            resolve_horizontal_segments(
                own.top.as_ref(),
                &above.cells,
                before_of(row_index - 1),
                &effective[row_index - 1],
                |borders| borders.bottom.as_ref(),
                start_col,
                end_col,
                column_edges,
                false,
                palette,
            )
        });
    let bottom_segments = rows.get(row_index + 1).map_or_else(Vec::new, |below| {
        resolve_horizontal_segments(
            own.bottom.as_ref(),
            &below.cells,
            before_of(row_index + 1),
            &effective[row_index + 1],
            |borders| borders.top.as_ref(),
            start_col,
            end_col,
            column_edges,
            true,
            palette,
        )
    });

    CellBorders {
        top: resolve_edge(&top_candidates, palette),
        bottom: resolve_edge(&bottom_candidates, palette),
        start: resolve_edge(&[left_end, own_start], palette),
        end: resolve_edge(&[own_end, right_start], palette),
        top_segments,
        bottom_segments,
    }
}

fn resolve_separated_cell_borders(
    effective: &TableBorders,
    palette: Option<&ResolvedPalette>,
) -> CellBorders {
    CellBorders {
        top: resolve_edge(&[effective.top.as_ref()], palette),
        start: resolve_edge(&[effective.start.as_ref()], palette),
        bottom: resolve_edge(&[effective.bottom.as_ref()], palette),
        end: resolve_edge(&[effective.end.as_ref()], palette),
        top_segments: Vec::new(),
        bottom_segments: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_horizontal_segments<'a>(
    own: Option<&'a BorderEdge>,
    adjacent: &'a [TableCell],
    adjacent_before: usize,
    adjacent_borders: &'a [TableBorders],
    adjacent_side: impl Fn(&'a TableBorders) -> Option<&'a BorderEdge>,
    start_col: usize,
    end_col: usize,
    column_edges: &[i32],
    own_first: bool,
    palette: Option<&ResolvedPalette>,
) -> Vec<ResolvedBorderSegment> {
    let mut breaks = vec![start_col, end_col];
    let mut adjacent_ranges = Vec::new();
    let mut cell_start = adjacent_before;
    for (cell, borders) in adjacent.iter().zip(adjacent_borders) {
        let span = cell.properties.grid_span.unwrap_or(1).max(1) as usize;
        let cell_end = cell_start.saturating_add(span);
        if cell_start < end_col && start_col < cell_end {
            let overlap_start = cell_start.max(start_col);
            let overlap_end = cell_end.min(end_col);
            breaks.push(overlap_start);
            breaks.push(overlap_end);
            adjacent_ranges.push((overlap_start, overlap_end, adjacent_side(borders)));
        }
        cell_start = cell_end;
        if cell_start >= end_col {
            break;
        }
    }
    breaks.sort_unstable();
    breaks.dedup();

    let coordinate = |column: usize| {
        column_edges
            .get(column)
            .copied()
            .or_else(|| column_edges.last().copied())
            .unwrap_or(0)
    };
    let cell_start_x = coordinate(start_col);
    let mut segments: Vec<ResolvedBorderSegment> = Vec::new();
    for window in breaks.windows(2) {
        let (segment_start, segment_end) = (window[0], window[1]);
        if segment_start >= segment_end {
            continue;
        }
        let mut candidates = Vec::new();
        if own_first {
            candidates.push(own);
        }
        candidates.extend(
            adjacent_ranges
                .iter()
                .filter(|(start, end, _)| *start < segment_end && segment_start < *end)
                .map(|(_, _, edge)| *edge),
        );
        if !own_first {
            candidates.push(own);
        }
        let Some(edge) = resolve_edge(&candidates, palette) else {
            continue;
        };
        let offset = Twip(coordinate(segment_start) - cell_start_x);
        let length = Twip((coordinate(segment_end) - coordinate(segment_start)).max(0));
        if length.is_zero() {
            continue;
        }
        if let Some(previous) = segments.last_mut()
            && previous.edge == edge
            && previous.offset + previous.length == offset
        {
            previous.length = previous.length + length;
        } else {
            segments.push(ResolvedBorderSegment {
                offset,
                length,
                edge,
            });
        }
    }
    segments
}

fn cell_column_range(row: &[TableCell], index: usize, before: usize) -> (usize, usize) {
    let start = before
        + row
            .iter()
            .take(index)
            .map(|cell| cell.properties.grid_span.unwrap_or(1).max(1) as usize)
            .sum::<usize>();
    let span = row[index].properties.grid_span.unwrap_or(1).max(1) as usize;
    (start, start.saturating_add(span))
}

fn push_overlapping_edges<'a>(
    candidates: &mut Vec<Option<&'a BorderEdge>>,
    row: &'a [TableCell],
    before: usize,
    borders: &'a [TableBorders],
    start_col: usize,
    end_col: usize,
    side: impl Fn(&'a TableBorders) -> Option<&'a BorderEdge>,
) {
    let mut cell_start = before;
    for (cell, borders) in row.iter().zip(borders) {
        let span = cell.properties.grid_span.unwrap_or(1).max(1) as usize;
        let cell_end = cell_start.saturating_add(span);
        if cell_start < end_col && start_col < cell_end {
            candidates.push(side(borders));
        }
        cell_start = cell_end;
        if cell_start >= end_col {
            break;
        }
    }
}

fn effective_border<'a>(
    cell: Option<&'a BorderEdge>,
    table: Option<&'a BorderEdge>,
) -> Option<&'a BorderEdge> {
    match cell {
        Some(edge) if matches!(edge.style.as_str(), "" | "none") => table,
        Some(edge) => Some(edge),
        None => table,
    }
}

pub(crate) fn resolve_edge(
    candidates: &[Option<&BorderEdge>],
    palette: Option<&ResolvedPalette>,
) -> Option<ResolvedEdge> {
    let mut winner: Option<&BorderEdge> = None;
    for edge in candidates.iter().filter_map(|candidate| *candidate) {
        if edge.style == "nil" {
            return None;
        }
        if !is_visible_border(edge) {
            continue;
        }
        if winner.is_none_or(|current| border_rank(edge, palette) > border_rank(current, palette)) {
            winner = Some(edge);
        }
    }
    let winner = winner?;
    let color = edge_color(winner, palette);
    let width = winner
        .size_eighth_points
        .map_or(Twip(10), |sz| Twip(((sz * 20) / 8).max(1) as i32));
    Some(ResolvedEdge {
        color,
        width,
        pattern: border_pattern(&winner.style),
    })
}

#[must_use]
pub fn border_pattern(style: &str) -> BorderPattern {
    match style {
        "double" => BorderPattern::Double,
        "dotted" => BorderPattern::Dotted,
        "dashed" | "dashSmallGap" => BorderPattern::Dashed,
        "dotDash" | "dashDotStroked" => BorderPattern::DotDash,
        "dotDotDash" => BorderPattern::DotDotDash,
        _ => BorderPattern::Solid,
    }
}

fn is_visible_border(edge: &BorderEdge) -> bool {
    !matches!(edge.style.as_str(), "" | "nil" | "none")
}

fn edge_color(edge: &BorderEdge, palette: Option<&ResolvedPalette>) -> [u8; 4] {
    if let Some(theme) = edge.theme_color
        && let Some(palette) = palette
    {
        return apply_tint_shade(
            palette.slot(theme.slot),
            theme.theme_tint.map(tint_shade_factor),
            theme.theme_shade.map(tint_shade_factor),
        );
    }
    edge.color.map_or([0, 0, 0, 255], |c| [c.r, c.g, c.b, 255])
}

fn border_rank(edge: &BorderEdge, palette: Option<&ResolvedPalette>) -> (u32, u32, u32) {
    let width = edge.size_eighth_points.unwrap_or(0);
    let style: u32 = match edge.style.as_str() {
        "double" => 3,
        "single" => 2,
        "dashed" | "dashSmallGap" | "dotted" | "dotDash" | "dashDotStroked" | "dotDotDash" => 1,
        _ => 0,
    };
    let rgba = edge_color(edge, palette);
    let luminance = u32::from(rgba[0]) + u32::from(rgba[1]) + u32::from(rgba[2]);
    (width, style, 765 - luminance)
}

pub use crate::docs::model::v1::{
    append_node_plain_text, node_plain_text, node_plain_text_with_projection,
};

fn collect_items<'a>(
    inlines: &'a [InlineNode],
    out: &mut Vec<FlowItem<'a>>,
    shaper: &dyn LineShaper,
    width: Twip,
    ctx: &mut FlowCtx,
) {
    collect_items_with_measure(inlines, out, shaper, width, ctx, None);
}

#[derive(Clone, Copy)]
enum IntrinsicPass {
    Minimum,
    Preferred,
}

fn collect_items_with_measure<'a>(
    inlines: &'a [InlineNode],
    out: &mut Vec<FlowItem<'a>>,
    shaper: &dyn LineShaper,
    width: Twip,
    ctx: &mut FlowCtx,
    intrinsic: Option<IntrinsicPass>,
) {
    let mut comment_starts: Vec<usize> = Vec::new();
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => {
                let mut styled = Vec::new();
                push_styled_runs(&run.text, &run.properties, ctx, &mut styled);
                out.extend(styled.into_iter().map(FlowItem::Run));
            }
            InlineNode::Tab(_) => out.push(FlowItem::Tab),
            InlineNode::PositionalTab(tab) => out.push(FlowItem::PositionalTab {
                alignment: tab.alignment,
                relative_to: tab.relative_to,
                leader: tab.leader,
            }),
            InlineNode::Symbol(symbol) => out.push(FlowItem::Run(symbol_glyph_run(symbol, ctx))),
            InlineNode::Break(node) => out.push(FlowItem::Break(node.kind)),
            InlineNode::Drawing(drawing) => {
                let measure = match intrinsic {
                    None if ctx.fit.fits_images() => Some(width),
                    _ => None,
                };
                if let Some(item) = image_item(drawing, measure, ctx) {
                    out.push(item);
                }
            }
            InlineNode::EmbeddedObject(object) if object.anchor.is_some() => {
                if intrinsic.is_none()
                    && let Some(anchor) = &object.anchor
                {
                    out.extend(float_flow_items(anchor, &object.extent, width));
                }
            }
            InlineNode::EmbeddedObject(object) => {
                embedded_object_items(object, out, shaper, ctx);
            }
            InlineNode::AnchoredDrawing(drawing) => {
                if intrinsic.is_none() {
                    out.extend(float_flow_items(&drawing.anchor, &drawing.extent, width));
                }
            }
            InlineNode::Field(field) => {
                if let Some(glyph) = form_checkbox_glyph_run(field, ctx) {
                    out.push(FlowItem::Run(glyph));
                } else if matches!(field_kind(&field.instruction), FieldKind::Passthrough) {
                    collect_items_with_measure(&field.inlines, out, shaper, width, ctx, intrinsic);
                } else {
                    out.push(field_item(field, ctx));
                }
            }
            InlineNode::HorizontalRule(rule) => {
                let rule_width = if intrinsic.is_some() { Twip(1) } else { width };
                out.push(hr_item(rule, rule_width));
            }
            InlineNode::TextBox(text_box) if text_box.anchor.is_none() => {
                let box_width = intrinsic
                    .map(|pass| intrinsic_text_box_width(text_box, shaper, ctx, pass))
                    .unwrap_or(width);
                out.push(textbox_item(text_box, shaper, box_width, ctx))
            }
            InlineNode::TextBox(text_box) => {
                if intrinsic.is_none()
                    && let (Some(anchor), Some(extent)) = (&text_box.anchor, &text_box.extent)
                {
                    out.extend(float_flow_items(anchor, extent, width));
                }
            }
            InlineNode::Group(group) => {
                if intrinsic.is_none()
                    && let Some(anchor) = &group.anchor
                {
                    out.extend(float_flow_items(anchor, &group.extent, width));
                }
            }
            InlineNode::Hyperlink(hyperlink) => {
                collect_items_with_measure(&hyperlink.inlines, out, shaper, width, ctx, intrinsic)
            }
            InlineNode::NoteReference(reference) => {
                out.push(FlowItem::NoteReference(NoteMarker {
                    kind: reference.kind,
                    note: reference.note,
                }));
                out.push(FlowItem::Run(note_reference_run(reference, ctx)));
            }
            InlineNode::NoteNumberMark(mark) => {
                if let Some(label) = ctx.note_label.map(str::to_owned) {
                    out.push(FlowItem::Run(note_number_run(mark, &label, ctx)));
                }
            }
            InlineNode::CommentReference(_) => {}
            InlineNode::CommentRangeStart(_) if ctx.review_view == ReviewView::Markup => {
                comment_starts.push(out.len());
            }
            InlineNode::CommentRangeEnd(_) if ctx.review_view == ReviewView::Markup => {
                if let Some(start) = comment_starts.pop() {
                    for item in &mut out[start..] {
                        if let FlowItem::Run(run) = item {
                            run.highlight = Some(COMMENT_HIGHLIGHT);
                        }
                    }
                }
            }
            InlineNode::Revision(revision) => {
                let contributes = revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup);
                if contributes || ctx.review_view == ReviewView::Markup {
                    let start = out.len();
                    collect_items_with_measure(
                        &revision.inlines,
                        out,
                        shaper,
                        width,
                        ctx,
                        intrinsic,
                    );
                    if ctx.review_view == ReviewView::Markup {
                        apply_revision_markup(
                            &mut out[start..],
                            revision.kind,
                            revision.author.as_deref(),
                        );
                    }
                }
            }
            InlineNode::Sdt(sdt) => {
                if let Some(glyph) = sdt_checkbox_glyph_run(sdt, ctx) {
                    out.push(FlowItem::Run(glyph));
                } else {
                    collect_items_with_measure(&sdt.inlines, out, shaper, width, ctx, intrinsic);
                }
            }
            InlineNode::Math(math) => {
                let base = styled_owned_run("x".to_owned(), &RunProperties::default(), ctx);
                if let Some(expression) = &math.expression
                    && let Some(math_box) = layout_math_expression(shaper, expression, &base, 1_000)
                {
                    out.push(FlowItem::Math {
                        size: math_box.size,
                        runs: math_box.runs,
                        rules: math_box.rules,
                    });
                } else {
                    let text = if math.text.is_empty() {
                        "[equation]".to_owned()
                    } else {
                        format!("[{}]", math.text)
                    };
                    out.push(FlowItem::Run(styled_owned_run(
                        text,
                        &RunProperties::default(),
                        ctx,
                    )));
                }
            }
            InlineNode::NoBreakHyphen(_) => {
                out.push(FlowItem::Run(styled_run(
                    "\u{2011}",
                    &RunProperties::default(),
                    ctx,
                )));
            }
            InlineNode::SoftHyphen(_) => {
                out.push(FlowItem::Run(styled_run(
                    "\u{00ad}",
                    &RunProperties::default(),
                    ctx,
                )));
            }
            _ => {}
        }
    }
}

fn embedded_object_items<'a>(
    object: &EmbeddedObject,
    out: &mut Vec<FlowItem<'a>>,
    shaper: &dyn LineShaper,
    ctx: &mut FlowCtx,
) {
    if object.kind == EmbeddedKind::Chart
        && let Some(item) = chart_item(object, shaper, ctx)
    {
        out.push(item);
        return;
    }
    if let Some(preview) = object.preview
        && let Some(media) = ctx.media.get(&preview)
    {
        let size = extent_to_size(&object.extent);
        if size.width.raw() > 0 && size.height.raw() > 0 {
            out.push(FlowItem::Image {
                media: media.part_name.clone(),
                size,
                crop: None,
                opacity: None,
                transform: InlineTransform::default(),
            });
            return;
        }
    }

    out.push(FlowItem::Run(styled_owned_run(
        embedded_object_label(object).to_owned(),
        &RunProperties::default(),
        ctx,
    )));
}

fn chart_item<'a>(
    object: &EmbeddedObject,
    shaper: &dyn LineShaper,
    ctx: &mut FlowCtx,
) -> Option<FlowItem<'a>> {
    let size = extent_to_size(&object.extent);
    if size.width.raw() <= 0 || size.height.raw() <= 0 {
        return None;
    }
    let chart = ctx.chart_index.get(ctx.definitions, object.id)?;
    if !chart::has_drawable_content(chart) {
        return None;
    }
    let chart_palette = ctx.palette.or(Some(&OFFICE_PALETTE));
    let style = chart_style(chart_palette);
    let colors = |color: Color| run_color(Some(color), chart_palette);
    let primitives = {
        let mut shape_label = |text: &str, style: &chart::ChartTextStyle| {
            chart_label(text, &chart_run_properties(style), shaper, ctx)
        };
        chart::compose_chart(chart, size, &style, &colors, &mut shape_label)
    };
    if primitives.is_empty() {
        return None;
    }
    Some(FlowItem::Chart {
        size,
        primitives,
        model_len: embedded_object_label(object).len() as u32,
    })
}

pub(crate) fn floating_chart_primitives(
    document: &Document,
    object: &EmbeddedObject,
    shaper: &dyn LineShaper,
) -> Option<Vec<ChartPrimitive>> {
    if object.kind != EmbeddedKind::Chart {
        return None;
    }
    let resolver = FontResolver::new();
    let mut report = FontResolutionReport::new();
    let palette = document
        .definitions()
        .color_scheme
        .as_ref()
        .map(resolve_palette);
    let declared_fonts = DeclaredFamilies::from_font_table(&document.definitions().font_table);
    let notes = NoteFlow::default();
    let mut ctx = FlowCtx {
        fit: MeasureFit::Bleed,
        review_view: ReviewView::Editing,
        resolver: &resolver,
        scheme: document.definitions().font_scheme.as_ref(),
        declared_fonts: &declared_fonts,
        report: &mut report,
        default_tab: tabs::default_tab_stop(document.definitions().settings.default_tab_stop),
        media: &document.definitions().media,
        palette: palette.as_ref(),
        cascade: StyleCascade::new(document.definitions()),
        para_style: None,
        table_style: None,
        sections: &[],
        definitions: document.definitions(),
        numbering: NumberingState::new(),
        folds: &FoldSet::EMPTY,
        suppress_above_level: None,
        resume_snapshot: None,
        text_scale: 100_000,
        line_spacing_reduction: 0,
        line_grid: None,
        table_depth: 0,
        paragraph_float_exclusions: None,
        note_label: notes.label,
        note_labels: notes.labels,
        chart_index: ChartIndex::default(),
    };
    match chart_item(object, shaper, &mut ctx)? {
        FlowItem::Chart { primitives, .. } => Some(primitives),
        _ => None,
    }
}

fn chart_run_properties(style: &chart::ChartTextStyle) -> RunProperties {
    use crate::docs::model::v1::{FontName, FontRef, ThemeFont, ThemeFontRef};
    let mut properties = RunProperties {
        size_half_points: Some(style.size.div_ceil(50).max(1)),
        bold: Some(style.bold),
        italic: Some(style.italic),
        color: Some(Color::Rgb(crate::docs::model::v1::RgbColor {
            r: style.color[0],
            g: style.color[1],
            b: style.color[2],
        })),
        ..RunProperties::default()
    };
    let Some(typeface) = style.typeface.as_deref().filter(|face| !face.is_empty()) else {
        return properties;
    };
    let theme = |slot| Some(FontRef::Theme(ThemeFont { slot }));
    match typeface {
        "+mn-lt" => {
            properties.font_ref = theme(ThemeFontRef::MinorAscii);
            properties.font_ref_h_ansi = theme(ThemeFontRef::MinorHAnsi);
        }
        "+mj-lt" => {
            properties.font_ref = theme(ThemeFontRef::MajorAscii);
            properties.font_ref_h_ansi = theme(ThemeFontRef::MajorHAnsi);
        }
        "+mn-ea" => properties.font_ref_east_asia = theme(ThemeFontRef::MinorEastAsia),
        "+mj-ea" => properties.font_ref_east_asia = theme(ThemeFontRef::MajorEastAsia),
        "+mn-cs" => properties.font_ref_cs = theme(ThemeFontRef::MinorBidi),
        "+mj-cs" => properties.font_ref_cs = theme(ThemeFontRef::MajorBidi),
        reference if reference.starts_with('+') => {}
        name => {
            let named = Some(FontRef::Named(FontName {
                name: name.to_owned(),
            }));
            properties.font_ref = named.clone();
            properties.font_ref_h_ansi = named;
        }
    }
    properties
}

fn chart_label(
    text: &str,
    base: &RunProperties,
    shaper: &dyn LineShaper,
    ctx: &mut FlowCtx,
) -> Option<chart::ChartLabel> {
    if text.is_empty() {
        return None;
    }
    let styled = styled_owned_run(text.to_owned(), base, ctx);
    let node = NodeId::from_parts(1, 1).expect("fixed valid chart shaping id");
    let range = ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0));
    let layout = shaper.shape_paragraph(&[styled], tabs::unwrapped_constraints(), range);
    let line = layout.lines.first()?;
    let width = line
        .runs
        .iter()
        .map(|run| safe_add(run.origin.x, run_advance(run)))
        .max()
        .unwrap_or(Twip::ZERO);
    if width.raw() <= 0 {
        return None;
    }
    let mut runs = line.runs.clone();
    for run in &mut runs {
        run.node = None;
        for glyph in &mut run.glyphs {
            glyph.cluster = 0;
        }
    }
    Some(chart::ChartLabel {
        runs,
        width,
        ascent: line.ascent,
        descent: line.descent,
    })
}

pub(crate) fn chart_style(palette: Option<&ResolvedPalette>) -> chart::ChartStyle {
    let mut style = chart::ChartStyle::default();
    if let Some(palette) = palette {
        style.accents = [
            palette.slot(ThemeColorRef::Accent1),
            palette.slot(ThemeColorRef::Accent2),
            palette.slot(ThemeColorRef::Accent3),
            palette.slot(ThemeColorRef::Accent4),
            palette.slot(ThemeColorRef::Accent5),
            palette.slot(ThemeColorRef::Accent6),
        ];
    }
    style
}

fn embedded_object_label(object: &EmbeddedObject) -> &'static str {
    match &object.kind {
        EmbeddedKind::Chart => "[chart]",
        EmbeddedKind::Diagram => "[diagram]",
        EmbeddedKind::OleObject => "[object]",
        EmbeddedKind::Other(_) => "[object]",
    }
}

fn note_reference_run(reference: &NoteReference, ctx: &mut FlowCtx) -> StyledRun<'static> {
    let label = ctx
        .note_labels
        .and_then(|labels| labels.label(reference.kind, reference.note))
        .map(str::to_owned);
    let text = label.unwrap_or_else(|| {
        let ordinal = match reference.kind {
            NoteKind::Footnote => note_ordinal(&ctx.definitions.footnotes, reference.note),
            NoteKind::Endnote => note_ordinal(&ctx.definitions.endnotes, reference.note),
        };
        ordinal.map_or_else(|| "?".to_owned(), |n| n.to_string())
    });
    styled_owned_run(text, &note_reference_properties(), ctx)
}

fn note_ordinal<V>(
    notes: &DefinitionMap<crate::docs::model::v1::NoteId, V>,
    note: crate::docs::model::v1::NoteId,
) -> Option<usize> {
    notes
        .iter()
        .position(|(id, _)| *id == note)
        .map(|index| index + 1)
}

fn note_reference_properties() -> RunProperties {
    RunProperties {
        vertical_alignment: Some(VerticalAlignment::Superscript),
        ..RunProperties::default()
    }
}

fn note_number_run(mark: &NoteNumberMark, label: &str, ctx: &mut FlowCtx) -> StyledRun<'static> {
    let mut properties = mark.properties.clone();
    if properties.vertical_alignment.is_none() {
        properties.vertical_alignment = Some(VerticalAlignment::Superscript);
    }
    styled_owned_run(label.to_owned(), &properties, ctx)
}

fn float_clearance(anchor: &DrawingAnchor, extent: &Extent) -> Option<Twip> {
    if !matches!(
        anchor.vertical.relative_from,
        VerticalAnchor::Paragraph | VerticalAnchor::Line
    ) {
        return None;
    }
    let offset_emu = match anchor.vertical.position {
        VerticalPosition::Offset(offset) => offset,
        VerticalPosition::Align(crate::docs::model::v1::VerticalAlign::Top) => 0,
        _ => return None,
    };
    let height = emu_to_twip_extent(
        offset_emu
            .saturating_add(extent.height_emu)
            .saturating_add(anchor.wrap_distances.bottom_emu)
            .max(0),
    );
    (height.raw() > 0).then_some(height)
}

fn float_band(anchor: &DrawingAnchor, extent: &Extent, content_width: Twip) -> (Twip, Twip) {
    let object = emu_to_twip_extent(extent.width_emu);
    let start = match anchor.horizontal.position {
        HorizontalPosition::Align(HorizontalAlign::Left | HorizontalAlign::Inside) => Twip::ZERO,
        HorizontalPosition::Align(HorizontalAlign::Right | HorizontalAlign::Outside) => {
            Twip((content_width.raw() - object.raw()).max(0))
        }
        HorizontalPosition::Align(HorizontalAlign::Center) => {
            Twip(((content_width.raw() - object.raw()) / 2).max(0))
        }
        HorizontalPosition::Offset(offset) => emu_to_twip_offset(offset),
    };
    (
        start - emu_to_twip_extent(anchor.wrap_distances.start_emu),
        start + object + emu_to_twip_extent(anchor.wrap_distances.end_emu),
    )
}

fn float_contour(
    anchor: &DrawingAnchor,
    extent: &Extent,
    content_width: Twip,
) -> Option<Vec<crate::docs::layout::wrap_contour::ContourBand>> {
    let offset_emu = match anchor.vertical.position {
        VerticalPosition::Offset(offset) => offset,
        VerticalPosition::Align(crate::docs::model::v1::VerticalAlign::Top) => 0,
        _ => return None,
    };
    let (band_start, _) = float_band(anchor, extent, content_width);
    let object = crate::docs::layout::units::Rect::new(
        Point::new(
            band_start + emu_to_twip_extent(anchor.wrap_distances.start_emu),
            emu_to_twip_offset(offset_emu),
        ),
        Size::new(
            emu_to_twip_extent(extent.width_emu),
            emu_to_twip_extent(extent.height_emu),
        ),
    );
    anchor_contour(anchor, object)
}

fn float_contour_exclusions(
    anchor: &DrawingAnchor,
    extent: &Extent,
    content_width: Twip,
) -> Option<Vec<crate::docs::layout::wrap_contour::BandExclusion>> {
    let bands = float_contour(anchor, extent, content_width)?;
    Some(contour_exclusions(
        &bands,
        emu_to_twip_extent(anchor.wrap_distances.start_emu),
        emu_to_twip_extent(anchor.wrap_distances.end_emu),
        Twip::ZERO,
        content_width,
        wrap_sides(anchor),
        Twip::ZERO,
    ))
}

fn float_flow_items<'a>(
    anchor: &DrawingAnchor,
    extent: &Extent,
    content_width: Twip,
) -> Vec<FlowItem<'a>> {
    let Some(height) = float_clearance(anchor, extent) else {
        return Vec::new();
    };
    if anchor.wrap == WrapMode::TopAndBottom {
        return vec![FlowItem::FloatBarrier { height }];
    }
    if !matches!(
        anchor.wrap,
        WrapMode::Square | WrapMode::Tight | WrapMode::Through
    ) || !matches!(
        anchor.horizontal.relative_from,
        HorizontalAnchor::Margin | HorizontalAnchor::Column
    ) {
        return Vec::new();
    }
    if let Some(bands) = float_contour_exclusions(anchor, extent, content_width) {
        return bands
            .into_iter()
            .map(|band| FlowItem::FloatExclusion {
                side: band.side,
                width: band.width,
                top: band.top,
                height: band.bottom,
            })
            .collect();
    }
    let (band_start, band_end) = float_band(anchor, extent, content_width);
    band_exclusion(
        band_start,
        band_end,
        Twip::ZERO,
        content_width,
        wrap_sides(anchor),
    )
    .map(|exclusion| FlowItem::FloatExclusion {
        side: exclusion.side,
        width: exclusion.width,
        top: Twip::ZERO,
        height,
    })
    .into_iter()
    .collect()
}

fn paragraph_wrap_carries(
    paragraph: &Paragraph,
    content_width: Twip,
) -> Vec<ParagraphFloatExclusion> {
    let mut carries = Vec::new();
    for inline in &paragraph.inlines {
        let carry = match inline {
            InlineNode::AnchoredDrawing(drawing) => {
                wrap_carries(&drawing.anchor, drawing.extent, content_width)
            }
            InlineNode::TextBox(text_box) => match (&text_box.anchor, &text_box.extent) {
                (Some(anchor), Some(extent)) => wrap_carries(anchor, *extent, content_width),
                _ => Vec::new(),
            },
            InlineNode::EmbeddedObject(object) => match &object.anchor {
                Some(anchor) => wrap_carries(anchor, object.extent, content_width),
                None => Vec::new(),
            },
            InlineNode::Group(group) => match &group.anchor {
                Some(anchor) => wrap_carries(anchor, group.extent, content_width),
                None => Vec::new(),
            },
            _ => Vec::new(),
        };
        carries.extend(carry);
    }
    carries
}

fn wrap_carries(
    anchor: &DrawingAnchor,
    extent: Extent,
    content_width: Twip,
) -> Vec<ParagraphFloatExclusion> {
    if anchor.behind_doc
        || !matches!(
            anchor.wrap,
            WrapMode::Square | WrapMode::Tight | WrapMode::Through
        )
        || !matches!(
            anchor.horizontal.relative_from,
            HorizontalAnchor::Margin | HorizontalAnchor::Column
        )
    {
        return Vec::new();
    }
    let Some(height) = float_clearance(anchor, &extent) else {
        return Vec::new();
    };
    if let Some(bands) = float_contour_exclusions(anchor, &extent, content_width) {
        return bands
            .into_iter()
            .map(|band| ParagraphFloatExclusion {
                side: band.side,
                width: band.width,
                top: band.top,
                height: band.bottom,
            })
            .collect();
    }
    let (band_start, band_end) = float_band(anchor, &extent, content_width);
    band_exclusion(
        band_start,
        band_end,
        Twip::ZERO,
        content_width,
        wrap_sides(anchor),
    )
    .map(|exclusion| ParagraphFloatExclusion {
        side: exclusion.side,
        width: exclusion.width,
        top: Twip::ZERO,
        height,
    })
    .into_iter()
    .collect()
}

fn prepend_paragraph_float_exclusions<'a>(
    paragraph: NodeId,
    items: &mut Vec<FlowItem<'a>>,
    ctx: &FlowCtx<'_>,
) {
    let Some(exclusions) = ctx
        .paragraph_float_exclusions
        .and_then(|by_paragraph| by_paragraph.get(&paragraph))
    else {
        return;
    };
    prepend_explicit_float_exclusions(exclusions, items);
}

fn prepend_explicit_float_exclusions<'a>(
    exclusions: &[ParagraphFloatExclusion],
    items: &mut Vec<FlowItem<'a>>,
) {
    for exclusion in exclusions.iter().rev() {
        if exclusion.width.raw() > 0 && exclusion.height > exclusion.top {
            items.insert(
                0,
                FlowItem::FloatExclusion {
                    side: exclusion.side,
                    width: exclusion.width,
                    top: exclusion.top,
                    height: exclusion.height,
                },
            );
        }
    }
}

fn normalize_float_barriers(items: &mut Vec<FlowItem<'_>>) {
    let height = items
        .iter()
        .filter_map(|item| match item {
            FlowItem::FloatBarrier { height } => Some(*height),
            _ => None,
        })
        .max();
    let Some(height) = height else {
        return;
    };
    items.retain(|item| !matches!(item, FlowItem::FloatBarrier { .. }));
    items.insert(0, FlowItem::FloatBarrier { height });
}

fn textbox_item(
    text_box: &TextBox,
    shaper: &dyn LineShaper,
    width: Twip,
    ctx: &mut FlowCtx,
) -> FlowItem<'static> {
    let authored_size = text_box.extent.as_ref().map(extent_to_size);
    let outer_width = authored_size
        .map(|size| size.width)
        .filter(|width| width.raw() > 0)
        .unwrap_or(width)
        .max(Twip(1));
    let authored_height = authored_size
        .map(|size| size.height)
        .filter(|height| height.raw() > 0);
    let flowed = flow_text_box_with_ctx(
        &text_box.blocks,
        &text_box.body_properties,
        shaper,
        outer_width,
        authored_height,
        ctx,
    );
    FlowItem::TextBox {
        blocks: flowed.blocks,
        size: flowed.size,
        border: text_box.border.map(text_box_stroke),
        fill: text_box.fill.as_ref().map(|fill| rgba(fill.flat_color())),
        content_layout: flowed.content_layout,
    }
}

fn intrinsic_text_box_width(
    text_box: &TextBox,
    shaper: &dyn LineShaper,
    ctx: &mut FlowCtx,
    pass: IntrinsicPass,
) -> Twip {
    if let Some(authored) = text_box
        .extent
        .as_ref()
        .map(extent_to_size)
        .map(|size| size.width)
        .filter(|width| width.raw() > 0)
    {
        return authored;
    }

    let (local_scale, local_reduction) = text_box_text_adjustments(&text_box.body_properties);
    let previous_scale = ctx.text_scale;
    let previous_reduction = ctx.line_spacing_reduction;
    ctx.text_scale = ((u64::from(previous_scale) * u64::from(local_scale)) / 100_000)
        .min(u64::from(u32::MAX)) as u32;
    ctx.line_spacing_reduction = combine_percentage_reductions(previous_reduction, local_reduction);
    let (minimum, preferred) =
        block_intrinsic(&text_box.blocks, shaper, ctx, ctx.table_style.as_ref());
    ctx.text_scale = previous_scale;
    ctx.line_spacing_reduction = previous_reduction;
    let content = match pass {
        IntrinsicPass::Minimum => minimum,
        IntrinsicPass::Preferred => preferred,
    };
    let insets = text_box_insets(&text_box.body_properties);
    clamp_twip(
        i64::from(content)
            .saturating_add(i64::from(insets.left.raw()))
            .saturating_add(i64::from(insets.right.raw())),
    )
    .max(Twip(1))
}

pub(crate) struct FlowedTextBox {
    pub(crate) blocks: Vec<BlockFragment>,
    pub(crate) size: Size,
    pub(crate) content_layout: TextBoxContentLayout,
}

pub(crate) fn flow_anchored_text_box(
    document: &Document,
    blocks: &[BlockNode],
    shaper: &dyn LineShaper,
    outer_size: Size,
    properties: &TextBoxBodyProperties,
) -> FlowedTextBox {
    let outer_width = outer_size.width.max(Twip(1));
    let authored_height = (outer_size.height.raw() > 0).then_some(outer_size.height);
    let insets = text_box_insets(properties);
    let inner_width = inner_text_box_width(outer_width, insets);
    let (text_scale, line_spacing_reduction) = text_box_text_adjustments(properties);
    let blocks = flow_running_blocks(
        document,
        blocks,
        shaper,
        inner_width,
        text_scale,
        line_spacing_reduction,
        NoteFlow::default(),
    );
    finish_text_box(blocks, outer_width, authored_height, insets, properties)
}

fn flow_text_box_with_ctx(
    blocks: &[BlockNode],
    properties: &TextBoxBodyProperties,
    shaper: &dyn LineShaper,
    outer_width: Twip,
    authored_height: Option<Twip>,
    ctx: &mut FlowCtx,
) -> FlowedTextBox {
    let insets = text_box_insets(properties);
    let inner_width = inner_text_box_width(outer_width, insets);
    let (local_scale, local_reduction) = text_box_text_adjustments(properties);
    let previous_scale = ctx.text_scale;
    let previous_reduction = ctx.line_spacing_reduction;
    let previous_para_style = ctx.para_style;
    ctx.text_scale = ((u64::from(previous_scale) * u64::from(local_scale)) / 100_000)
        .min(u64::from(u32::MAX)) as u32;
    ctx.line_spacing_reduction = combine_percentage_reductions(previous_reduction, local_reduction);
    let previous_fit = ctx.fit;
    ctx.fit = previous_fit.without_scroll();
    let (flowed, _float_floor) = flow_blocks(blocks, shaper, inner_width, ctx);
    ctx.fit = previous_fit;
    ctx.text_scale = previous_scale;
    ctx.line_spacing_reduction = previous_reduction;
    ctx.para_style = previous_para_style;
    finish_text_box(flowed, outer_width, authored_height, insets, properties)
}

#[derive(Clone, Copy)]
struct ResolvedTextBoxInsets {
    left: Twip,
    top: Twip,
    right: Twip,
    bottom: Twip,
}

fn text_box_insets(properties: &TextBoxBodyProperties) -> ResolvedTextBoxInsets {
    let insets = properties.insets;
    ResolvedTextBoxInsets {
        left: emu_to_twip_extent(i64::from(insets.left_emu)),
        top: emu_to_twip_extent(i64::from(insets.top_emu)),
        right: emu_to_twip_extent(i64::from(insets.right_emu)),
        bottom: emu_to_twip_extent(i64::from(insets.bottom_emu)),
    }
}

fn inner_text_box_width(outer_width: Twip, insets: ResolvedTextBoxInsets) -> Twip {
    Twip(
        outer_width
            .raw()
            .saturating_sub(insets.left.raw())
            .saturating_sub(insets.right.raw())
            .max(1),
    )
}

fn text_box_text_adjustments(properties: &TextBoxBodyProperties) -> (u32, u32) {
    match properties.auto_fit {
        TextBoxAutoFit::Normal {
            font_scale,
            line_spacing_reduction,
        } => (font_scale, line_spacing_reduction),
        TextBoxAutoFit::None | TextBoxAutoFit::Shape => (100_000, 0),
    }
}

fn combine_percentage_reductions(outer: u32, inner: u32) -> u32 {
    let retained_outer = 100_000u64.saturating_sub(u64::from(outer.min(100_000)));
    let retained_inner = 100_000u64.saturating_sub(u64::from(inner.min(100_000)));
    let retained = retained_outer.saturating_mul(retained_inner) / 100_000;
    100_000u32.saturating_sub(retained as u32)
}

fn finish_text_box(
    blocks: Vec<BlockFragment>,
    outer_width: Twip,
    authored_height: Option<Twip>,
    insets: ResolvedTextBoxInsets,
    properties: &TextBoxBodyProperties,
) -> FlowedTextBox {
    let content_height = blocks
        .iter()
        .map(BlockFragment::height)
        .fold(Twip::ZERO, |a, h| a + h);
    let natural_height = clamp_twip(
        i64::from(insets.top.raw())
            .saturating_add(i64::from(content_height.raw()))
            .saturating_add(i64::from(insets.bottom.raw())),
    )
    .max(Twip(1));
    let outer_height = match (properties.auto_fit, authored_height) {
        (TextBoxAutoFit::Shape, Some(authored)) => authored.max(natural_height),
        (TextBoxAutoFit::Shape, None) | (_, None) => natural_height,
        (_, Some(authored)) => authored.max(Twip(1)),
    };
    let inner_height = i64::from(outer_height.raw())
        .saturating_sub(i64::from(insets.top.raw()))
        .saturating_sub(i64::from(insets.bottom.raw()));
    let free = inner_height
        .saturating_sub(i64::from(content_height.raw()))
        .max(0);
    let vertical_offset = match properties.vertical_anchor {
        TextBoxVerticalAnchor::Top => 0,
        TextBoxVerticalAnchor::Center => free / 2,
        TextBoxVerticalAnchor::Bottom => free,
    };
    let origin_y = i64::from(insets.top.raw()).saturating_add(vertical_offset);
    FlowedTextBox {
        blocks,
        size: Size::new(outer_width, outer_height),
        content_layout: TextBoxContentLayout {
            origin: Point::new(insets.left, clamp_twip(origin_y)),
            clip_horizontal: properties.horizontal_overflow == TextBoxHorizontalOverflow::Clip,
            clip_vertical: !matches!(
                properties.vertical_overflow,
                TextBoxVerticalOverflow::Overflow
            ),
        },
    }
}

fn clamp_twip(value: i64) -> Twip {
    Twip(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

fn rgba(color: Rgba) -> [u8; 4] {
    [color.r, color.g, color.b, color.a]
}

fn text_box_stroke(stroke: ShapeStroke) -> TextBoxStroke {
    TextBoxStroke {
        color: rgba(stroke.color),
        width: emu_to_twip_extent(stroke.width_emu),
    }
}

fn field_item(field: &crate::docs::model::v1::Field, ctx: &mut FlowCtx) -> FlowItem<'static> {
    let kind = field_kind(&field.instruction);
    let cached = cached_result_text(&field.inlines);
    let value = if cached.is_empty() {
        match kind {
            FieldKind::Page | FieldKind::NumPages => "1".to_owned(),
            FieldKind::Passthrough => String::new(),
        }
    } else {
        cached
    };
    let style = field_style(&field.inlines, &value, ctx);
    let model_len = cached_result_text(&field.inlines).len() as u32;
    FlowItem::Field {
        kind,
        value,
        style,
        model_len,
    }
}

fn form_checkbox_glyph_run(
    field: &crate::docs::model::v1::Field,
    ctx: &mut FlowCtx,
) -> Option<StyledRun<'static>> {
    let FormFieldKind::CheckBox(checkbox) = &field.form.as_ref()?.kind else {
        return None;
    };
    let glyph = checkbox.glyph();
    let properties = field
        .inlines
        .iter()
        .find_map(|inline| match inline {
            InlineNode::Run(run) => Some(run.properties.clone()),
            _ => None,
        })
        .unwrap_or_default();
    Some(styled_owned_run(glyph.to_string(), &properties, ctx))
}

fn field_kind(instruction: &str) -> FieldKind {
    match PaginatedField::parse(instruction) {
        Some(PaginatedField::PageNumber) => FieldKind::Page,
        Some(PaginatedField::PageCount) => FieldKind::NumPages,
        None => FieldKind::Passthrough,
    }
}

fn cached_result_text(inlines: &[InlineNode]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => out.push_str(&run.text),
            InlineNode::Tab(_) => out.push('\t'),
            _ => {}
        }
    }
    out
}

fn field_style(inlines: &[InlineNode], value: &str, ctx: &mut FlowCtx) -> FieldStyle {
    let props = inlines.iter().find_map(|n| match n {
        InlineNode::Run(run) => Some(&run.properties),
        _ => None,
    });
    let styled = match props {
        Some(props) => styled_run(value, props, ctx),
        None => styled_run(value, &RunProperties::default(), ctx),
    };
    FieldStyle {
        font: styled.font,
        size: styled.size,
        character_scale_percent: styled.character_scale_percent,
        color: styled.color,
        bold: styled.bold,
        italic: styled.italic,
        letter_spacing: styled.letter_spacing,
        decoration: styled.decoration,
    }
}

fn image_item(
    drawing: &Drawing,
    measure: Option<Twip>,
    ctx: &FlowCtx,
) -> Option<FlowItem<'static>> {
    let part = ctx.media.get(&drawing.media)?.part_name.clone();
    let size = fit_box_to_measure(extent_to_size(drawing.extent.as_ref()?), measure);
    (size.width.raw() > 0 && size.height.raw() > 0).then_some(FlowItem::Image {
        media: part,
        size,
        crop: drawing.crop,
        opacity: drawing.opacity,
        transform: InlineTransform {
            rotation: drawing.rotation.unwrap_or(0),
            flip_h: drawing.flip_h,
            flip_v: drawing.flip_v,
        },
    })
}

fn hr_item(rule: &ModelHorizontalRule, width: Twip) -> FlowItem<'static> {
    let thickness = emu_to_twip_extent(rule.thickness_emu).max(Twip(1));
    let permille = i64::from(rule.width_permille).clamp(1, 1000);
    let rule_width = Twip(
        ((i64::from(width.raw()) * permille) / 1000).clamp(1, i64::from(width.raw().max(1))) as i32,
    );
    let slack = Twip((width.raw() - rule_width.raw()).max(0));
    let left = match rule.align {
        HorizontalRuleAlign::Left => Twip::ZERO,
        HorizontalRuleAlign::Center => Twip(slack.raw() / 2),
        HorizontalRuleAlign::Right => slack,
    };
    FlowItem::HorizontalRule(InlineRule {
        origin: Point::new(left, Twip::ZERO),
        size: Size::new(rule_width, thickness),
        color: [rule.color.r, rule.color.g, rule.color.b, rule.color.a],
    })
}

fn fit_box_to_measure(size: Size, measure: Option<Twip>) -> Size {
    let Some(measure) = measure else {
        return size;
    };
    let (w, h, m) = (size.width.raw(), size.height.raw(), measure.raw());
    if m <= 0 || w <= m || w <= 0 || h <= 0 {
        return size;
    }
    let scaled_h = ((i64::from(h) * i64::from(m)) / i64::from(w)).max(1) as i32;
    Size::new(Twip(m), Twip(scaled_h))
}

fn extent_to_size(extent: &Extent) -> Size {
    Size::new(
        emu_to_twip_extent(extent.width_emu),
        emu_to_twip_extent(extent.height_emu),
    )
}

fn shape_paragraph_items(
    shaper: &dyn LineShaper,
    items: &[FlowItem<'_>],
    tab_stops: &[TabStop],
    default_tab: Twip,
    constraints: LineConstraints,
    range: ModelRange,
) -> LineLayout {
    let note_positions = collect_note_positions(items, range.start.offset);
    let is_standalone = |item: &FlowItem<'_>| {
        matches!(
            item,
            FlowItem::TextBox { .. }
                | FlowItem::Chart { .. }
                | FlowItem::HorizontalRule(_)
                | FlowItem::FloatBarrier { .. }
        )
    };
    if !items.iter().any(is_standalone) {
        let mut layout =
            shape_inline_chunk(shaper, items, tab_stops, default_tab, constraints, range);
        attach_note_markers(&mut layout, &note_positions);
        return layout;
    }

    let mut out: Vec<Line> = Vec::new();
    let mut cursor_y = Twip::ZERO;
    let mut i = 0usize;
    while i < items.len() {
        match &items[i] {
            FlowItem::TextBox {
                blocks,
                size,
                border,
                fill,
                content_layout,
            } => {
                let line = textbox_line(
                    blocks.clone(),
                    *size,
                    *border,
                    *fill,
                    *content_layout,
                    range,
                );
                stack_lines(&mut out, vec![line], &mut cursor_y);
                i += 1;
            }
            FlowItem::Chart {
                size, primitives, ..
            } => {
                let line = chart_line(*size, primitives.clone(), range);
                stack_lines(&mut out, vec![line], &mut cursor_y);
                i += 1;
            }
            FlowItem::HorizontalRule(rule) => {
                let line = hr_line(*rule, range);
                stack_lines(&mut out, vec![line], &mut cursor_y);
                i += 1;
            }
            FlowItem::FloatBarrier { height } => {
                let line = float_barrier_line(*height, range);
                stack_lines(&mut out, vec![line], &mut cursor_y);
                i += 1;
            }
            _ => {
                let start = i;
                while i < items.len() && !is_standalone(&items[i]) {
                    i += 1;
                }
                let chunk = shape_inline_chunk(
                    shaper,
                    &items[start..i],
                    tab_stops,
                    default_tab,
                    constraints,
                    range,
                );
                stack_lines(&mut out, chunk.lines, &mut cursor_y);
            }
        }
    }
    let mut layout = LineLayout { lines: out };
    attach_note_markers(&mut layout, &note_positions);
    layout
}

fn collect_note_positions(items: &[FlowItem<'_>], base: u32) -> Vec<(u32, NoteMarker)> {
    let mut byte = base;
    let mut notes = Vec::new();
    for item in items {
        if let FlowItem::NoteReference(marker) = item {
            notes.push((byte, *marker));
        }
        byte = byte.saturating_add(item.model_bytes());
    }
    notes
}

fn attach_note_markers(layout: &mut LineLayout, notes: &[(u32, NoteMarker)]) {
    if layout.lines.is_empty() {
        return;
    }
    for (byte, marker) in notes {
        let mut target = layout.lines.len() - 1;
        for (index, line) in layout.lines.iter().enumerate() {
            let start = line.range.start.offset;
            let end = line.range.end.offset;
            if start <= *byte && (start == end || *byte < end) {
                target = index;
                break;
            }
            if *byte <= end {
                target = index;
                break;
            }
        }
        layout.lines[target].notes.push(*marker);
    }
}

fn shape_inline_chunk(
    shaper: &dyn LineShaper,
    items: &[FlowItem<'_>],
    tab_stops: &[TabStop],
    default_tab: Twip,
    constraints: LineConstraints,
    range: ModelRange,
) -> LineLayout {
    if items.iter().any(|item| {
        matches!(
            item,
            FlowItem::Image { .. } | FlowItem::Math { .. } | FlowItem::FloatExclusion { .. }
        )
    }) {
        let has_fields = items
            .iter()
            .any(|item| matches!(item, FlowItem::Field { .. }));
        if !has_fields && !tabs::needs_flow_layout(items, tab_stops) {
            return shape_text_with_objects(shaper, items, constraints, range);
        }
        return shape_complex_inline_with_objects(
            shaper,
            items,
            tab_stops,
            default_tab,
            constraints,
            range,
        );
    }
    if items
        .iter()
        .any(|item| matches!(item, FlowItem::Field { .. }))
    {
        shape_fielded_paragraph(shaper, items, tab_stops, default_tab, constraints, range)
    } else {
        shape_text_items(shaper, items, tab_stops, default_tab, constraints, range)
    }
}

fn shape_text_with_objects(
    shaper: &dyn LineShaper,
    items: &[FlowItem<'_>],
    constraints: LineConstraints,
    range: ModelRange,
) -> LineLayout {
    let mut runs = Vec::new();
    let mut images = Vec::new();
    let mut maths = Vec::new();
    let mut floats = Vec::new();
    let mut byte = 0u32;
    for item in items {
        match item {
            FlowItem::Run(run) => {
                byte = byte.saturating_add(run.text.len() as u32);
                runs.push(run.clone());
            }
            FlowItem::Image {
                media,
                size,
                crop,
                opacity,
                transform,
            } => images.push(InlineImageSpec {
                media: media.clone(),
                index: byte,
                size: *size,
                crop: *crop,
                opacity: *opacity,
                transform: *transform,
            }),
            FlowItem::Math { size, runs, rules } => maths.push(InlineMathSpec {
                index: byte,
                size: *size,
                runs: runs.clone(),
                rules: rules.clone(),
            }),
            FlowItem::FloatExclusion {
                side,
                width,
                top,
                height,
            } => floats.push(InlineFloatSpec {
                index: byte,
                side: *side,
                width: *width,
                top: *top,
                height: *height,
            }),
            _ => {}
        }
    }
    shaper.shape_paragraph_with_rich_inline_objects(
        &runs,
        &images,
        &maths,
        &floats,
        constraints,
        range,
    )
}

fn shape_complex_inline_with_objects(
    shaper: &dyn LineShaper,
    items: &[FlowItem<'_>],
    tab_stops: &[TabStop],
    default_tab: Twip,
    constraints: LineConstraints,
    range: ModelRange,
) -> LineLayout {
    let mut out = Vec::new();
    let mut cursor_y = Twip::ZERO;
    let mut start = 0usize;
    let mut left_floor = Twip::ZERO;
    let chunk_constraints = |left_floor: Twip| LineConstraints {
        first_line_indent: Twip(constraints.first_line_indent.raw() + left_floor.raw()),
        ..constraints
    };
    for (index, item) in items.iter().enumerate() {
        if !matches!(
            item,
            FlowItem::Image { .. } | FlowItem::Math { .. } | FlowItem::FloatExclusion { .. }
        ) {
            continue;
        }
        if start < index {
            let chunk = shape_inline_chunk(
                shaper,
                &items[start..index],
                tab_stops,
                default_tab,
                chunk_constraints(left_floor),
                range,
            );
            stack_lines(&mut out, chunk.lines, &mut cursor_y);
        }
        let object_line = match item {
            FlowItem::Image {
                media,
                size,
                crop,
                opacity,
                transform,
            } => image_line(media.clone(), *size, *crop, *opacity, *transform, range),
            FlowItem::Math { size, runs, rules } => {
                math_line(*size, runs.clone(), rules.clone(), range)
            }
            FlowItem::FloatExclusion { side, width, .. } => {
                if matches!(side, InlineFloatSide::Left) {
                    left_floor = left_floor.max(*width);
                }
                start = index + 1;
                continue;
            }
            _ => unreachable!(),
        };
        stack_lines(&mut out, vec![object_line], &mut cursor_y);
        start = index + 1;
    }
    if start < items.len() {
        let chunk = shape_inline_chunk(
            shaper,
            &items[start..],
            tab_stops,
            default_tab,
            chunk_constraints(left_floor),
            range,
        );
        stack_lines(&mut out, chunk.lines, &mut cursor_y);
    }
    LineLayout { lines: out }
}

fn shape_text_items(
    shaper: &dyn LineShaper,
    items: &[FlowItem<'_>],
    tab_stops: &[TabStop],
    default_tab: Twip,
    constraints: LineConstraints,
    range: ModelRange,
) -> LineLayout {
    if !tabs::needs_flow_layout(items, tab_stops) {
        let runs: Vec<StyledRun<'_>> = items
            .iter()
            .filter_map(|item| match item {
                FlowItem::Run(run) => Some(run.clone()),
                _ => None,
            })
            .collect();
        return shaper.shape_paragraph(&runs, constraints, range);
    }
    tabs::shape_with_flow(shaper, items, tab_stops, default_tab, constraints, range)
}

fn image_line(
    media: String,
    size: Size,
    crop: Option<crate::docs::model::v1::CropRect>,
    opacity: Option<u32>,
    transform: InlineTransform,
    range: ModelRange,
) -> Line {
    Line {
        runs: Vec::new(),
        ascent: size.height,
        descent: Twip::ZERO,
        height: size.height,
        clip: false,
        range,
        line_break: LineBreak::Wrap,
        page_break_after: false,
        bars: Vec::new(),
        images: vec![InlineImage {
            media,
            origin: Point::new(Twip::ZERO, Twip::ZERO),
            size,
            crop,
            opacity,
            transform,
        }],
        fields: Vec::new(),
        notes: Vec::new(),
        text_boxes: Vec::new(),
        rules: Vec::new(),
        tab_extents: Vec::new(),
        charts: Vec::new(),
    }
}

fn math_line(size: Size, runs: Vec<GlyphRun>, rules: Vec<InlineRule>, range: ModelRange) -> Line {
    Line {
        runs,
        ascent: size.height,
        descent: Twip::ZERO,
        height: size.height,
        clip: false,
        range,
        line_break: LineBreak::Wrap,
        page_break_after: false,
        bars: Vec::new(),
        images: Vec::new(),
        fields: Vec::new(),
        notes: Vec::new(),
        text_boxes: Vec::new(),
        rules,
        tab_extents: Vec::new(),
        charts: Vec::new(),
    }
}

fn float_barrier_line(height: Twip, range: ModelRange) -> Line {
    Line {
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
    }
}

fn textbox_line(
    blocks: Vec<BlockFragment>,
    size: Size,
    border: Option<TextBoxStroke>,
    fill: Option<[u8; 4]>,
    content_layout: TextBoxContentLayout,
    range: ModelRange,
) -> Line {
    Line {
        runs: Vec::new(),
        ascent: size.height,
        descent: Twip::ZERO,
        height: size.height,
        clip: false,
        range,
        line_break: LineBreak::Wrap,
        page_break_after: false,
        bars: Vec::new(),
        images: Vec::new(),
        fields: Vec::new(),
        notes: Vec::new(),
        text_boxes: vec![InlineTextBox {
            origin: Point::new(Twip::ZERO, Twip::ZERO),
            size,
            blocks,
            border,
            fill,
            content_layout,
        }],
        rules: Vec::new(),
        tab_extents: Vec::new(),
        charts: Vec::new(),
    }
}

fn chart_line(size: Size, primitives: Vec<ChartPrimitive>, range: ModelRange) -> Line {
    Line {
        runs: Vec::new(),
        ascent: size.height,
        descent: Twip::ZERO,
        height: size.height,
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
        charts: vec![InlineChart {
            origin: Point::new(Twip::ZERO, Twip::ZERO),
            size,
            primitives,
        }],
    }
}

fn hr_line(rule: InlineRule, range: ModelRange) -> Line {
    Line {
        runs: Vec::new(),
        ascent: rule.size.height,
        descent: Twip::ZERO,
        height: rule.size.height,
        clip: false,
        range,
        line_break: LineBreak::Wrap,
        page_break_after: false,
        bars: Vec::new(),
        images: Vec::new(),
        fields: Vec::new(),
        notes: Vec::new(),
        text_boxes: Vec::new(),
        rules: vec![rule],
        tab_extents: Vec::new(),
        charts: Vec::new(),
    }
}

fn stack_lines(out: &mut Vec<Line>, mut lines: Vec<Line>, cursor_y: &mut Twip) {
    let base = *cursor_y;
    for line in &mut lines {
        line.translate_contents_y(base);
    }
    *cursor_y = lines.iter().fold(base, |cursor, line| cursor + line.height);
    out.extend(lines);
}

const MAX_MATH_LAYOUT_TWIPS: i32 = 1 << 24;

#[derive(Clone)]
struct MathBox {
    size: Size,
    ascent: Twip,
    descent: Twip,
    runs: Vec<GlyphRun>,
    rules: Vec<InlineRule>,
}

fn layout_math_expression(
    shaper: &dyn LineShaper,
    expression: &MathExpression,
    base: &StyledRun<'_>,
    scale_permille: u16,
) -> Option<MathBox> {
    match expression {
        MathExpression::Text { value } => shape_math_text(shaper, value, base, scale_permille),
        MathExpression::Row { children } => {
            let children = children
                .iter()
                .map(|child| layout_math_expression(shaper, child, base, scale_permille))
                .collect::<Option<Vec<_>>>()?;
            math_row(children)
        }
        MathExpression::Fraction {
            numerator,
            denominator,
        } => {
            let child_scale = scaled_permille(scale_permille, 850);
            let numerator = layout_math_expression(shaper, numerator, base, child_scale)?;
            let denominator = layout_math_expression(shaper, denominator, base, child_scale)?;
            fraction_box(numerator, denominator, base.color, base.size)
        }
        MathExpression::Script {
            base: expression_base,
            subscript,
            superscript,
        } => {
            let expression_base =
                layout_math_expression(shaper, expression_base, base, scale_permille)?;
            let script_scale = scaled_permille(scale_permille, 700);
            let subscript = match subscript.as_deref() {
                Some(value) => Some(layout_math_expression(shaper, value, base, script_scale)?),
                None => None,
            };
            let superscript = match superscript.as_deref() {
                Some(value) => Some(layout_math_expression(shaper, value, base, script_scale)?),
                None => None,
            };
            script_box(expression_base, subscript, superscript, base.size)
        }
        MathExpression::Radical { degree, radicand } => {
            let radicand = layout_math_expression(shaper, radicand, base, scale_permille)?;
            let degree_scale = scaled_permille(scale_permille, 600);
            let degree = match degree.as_deref() {
                Some(value) => Some(layout_math_expression(shaper, value, base, degree_scale)?),
                None => None,
            };
            radical_box(shaper, degree, radicand, base, scale_permille)
        }
        MathExpression::Delimiter {
            open,
            close,
            content,
        } => {
            let mut children = Vec::new();
            if !open.is_empty() {
                children.push(shape_math_text(shaper, open, base, scale_permille)?);
            }
            children.push(layout_math_expression(
                shaper,
                content,
                base,
                scale_permille,
            )?);
            if !close.is_empty() {
                children.push(shape_math_text(shaper, close, base, scale_permille)?);
            }
            math_row(children)
        }
        MathExpression::Function { name, argument } => {
            let name = layout_math_expression(shaper, name, base, scale_permille)?;
            let argument = layout_math_expression(shaper, argument, base, scale_permille)?;
            math_row(vec![name, argument])
        }
        MathExpression::Nary {
            operator,
            lower,
            upper,
            base: operand,
        } => {
            let operator = shape_math_text(shaper, operator, base, scale_permille)?;
            let bound_scale = scaled_permille(scale_permille, 700);
            let lower = match lower.as_deref() {
                Some(value) => Some(layout_math_expression(shaper, value, base, bound_scale)?),
                None => None,
            };
            let upper = match upper.as_deref() {
                Some(value) => Some(layout_math_expression(shaper, value, base, bound_scale)?),
                None => None,
            };
            let operator = script_box(operator, lower, upper, base.size)?;
            let operand = layout_math_expression(shaper, operand, base, scale_permille)?;
            math_row(vec![operator, operand])
        }
        MathExpression::Accent {
            accent,
            base: accented,
        } => {
            let base_box = layout_math_expression(shaper, accented, base, scale_permille)?;
            let glyph = if accent.is_empty() {
                "\u{0302}"
            } else {
                accent.as_str()
            };
            let mark_scale = scaled_permille(scale_permille, 800);
            match shape_math_text(shaper, glyph, base, mark_scale) {
                Some(mark) => {
                    let gap = accent_gap(base, scale_permille);
                    Some(over_under_box(base_box, mark, gap, true))
                }
                None => Some(base_box),
            }
        }
        MathExpression::Limit {
            base: limit_base,
            limit,
            position,
        } => {
            let base_box = layout_math_expression(shaper, limit_base, base, scale_permille)?;
            let limit_scale = scaled_permille(scale_permille, 700);
            let limit_box = layout_math_expression(shaper, limit, base, limit_scale)?;
            let gap = accent_gap(base, scale_permille);
            let above = matches!(position, LimitPosition::Upper);
            Some(over_under_box(base_box, limit_box, gap, above))
        }
        MathExpression::Bar {
            position,
            base: barred,
        } => {
            let base_box = layout_math_expression(shaper, barred, base, scale_permille)?;
            let em = scaled_em(base, scale_permille);
            let top = matches!(position, BarPosition::Top);
            Some(bar_box(base_box, top, base.color, em))
        }
        MathExpression::GroupChar {
            character,
            position,
            base: grouped,
        } => {
            let base_box = layout_math_expression(shaper, grouped, base, scale_permille)?;
            let above = matches!(position, GroupPosition::Top);
            let glyph = if !character.is_empty() {
                character.as_str()
            } else if above {
                "\u{23DE}"
            } else {
                "\u{23DF}"
            };
            let mark_scale = scaled_permille(scale_permille, 800);
            match shape_math_text(shaper, glyph, base, mark_scale) {
                Some(mark) => {
                    let gap = accent_gap(base, scale_permille);
                    Some(over_under_box(base_box, mark, gap, above))
                }
                None => Some(base_box),
            }
        }
        MathExpression::Matrix { rows } => {
            let mut grid = Vec::with_capacity(rows.len());
            for row in rows {
                let mut cells = Vec::with_capacity(row.cells.len());
                for cell in &row.cells {
                    cells.push(layout_math_expression(shaper, cell, base, scale_permille)?);
                }
                grid.push(cells);
            }
            matrix_box(grid, scaled_em(base, scale_permille))
        }
        MathExpression::EqArray { rows } => {
            let mut row_boxes = Vec::with_capacity(rows.len());
            for row in rows {
                row_boxes.push(layout_math_expression(shaper, row, base, scale_permille)?);
            }
            eqarray_box(row_boxes, scaled_em(base, scale_permille))
        }
        MathExpression::PreScript {
            base: expression_base,
            subscript,
            superscript,
        } => {
            let expression_base =
                layout_math_expression(shaper, expression_base, base, scale_permille)?;
            let script_scale = scaled_permille(scale_permille, 700);
            let subscript = match subscript.as_deref() {
                Some(value) => Some(layout_math_expression(shaper, value, base, script_scale)?),
                None => None,
            };
            let superscript = match superscript.as_deref() {
                Some(value) => Some(layout_math_expression(shaper, value, base, script_scale)?),
                None => None,
            };
            pre_script_box(expression_base, subscript, superscript, base.size)
        }
        MathExpression::Box { content } | MathExpression::BorderBox { content, .. } => {
            layout_math_expression(shaper, content, base, scale_permille)
        }
    }
}

fn scaled_em(base: &StyledRun<'_>, scale_permille: u16) -> Twip {
    Twip(
        (i64::from(base.size.raw()) * i64::from(scale_permille) / 1_000)
            .clamp(1, i64::from(MAX_MATH_LAYOUT_TWIPS)) as i32,
    )
}

fn accent_gap(base: &StyledRun<'_>, scale_permille: u16) -> Twip {
    Twip((scaled_em(base, scale_permille).raw() / 12).max(6))
}

fn over_under_box(mut base: MathBox, mut accessory: MathBox, gap: Twip, above: bool) -> MathBox {
    let width = base.size.width.max(accessory.size.width);
    let base_x = Twip((width.raw() - base.size.width.raw()) / 2);
    let accessory_x = Twip((width.raw() - accessory.size.width.raw()) / 2);
    let (ascent, height) = if above {
        let base_y = safe_add(accessory.size.height, gap);
        translate_math_box(&mut accessory, accessory_x, Twip::ZERO);
        translate_math_box(&mut base, base_x, base_y);
        (
            safe_add(base_y, base.ascent),
            safe_add(base_y, base.size.height),
        )
    } else {
        let accessory_y = safe_add(base.size.height, gap);
        translate_math_box(&mut base, base_x, Twip::ZERO);
        translate_math_box(&mut accessory, accessory_x, accessory_y);
        (base.ascent, safe_add(accessory_y, accessory.size.height))
    };
    let mut runs = base.runs;
    runs.append(&mut accessory.runs);
    let mut rules = base.rules;
    rules.append(&mut accessory.rules);
    MathBox {
        size: Size::new(width, height),
        ascent,
        descent: height - ascent,
        runs,
        rules,
    }
}

fn bar_box(mut base: MathBox, top: bool, color: [u8; 4], em: Twip) -> MathBox {
    let thickness = Twip((em.raw() / 24).max(8));
    let gap = Twip((em.raw() / 16).max(8));
    let width = base.size.width;
    if top {
        let base_y = safe_add(thickness, gap);
        translate_math_box(&mut base, Twip::ZERO, base_y);
        let mut rules = base.rules;
        rules.insert(
            0,
            InlineRule {
                origin: Point::new(Twip::ZERO, Twip::ZERO),
                size: Size::new(width, thickness),
                color,
            },
        );
        let ascent = safe_add(base_y, base.ascent);
        let height = safe_add(base_y, base.size.height);
        MathBox {
            size: Size::new(width, height),
            ascent,
            descent: height - ascent,
            runs: base.runs,
            rules,
        }
    } else {
        let rule_y = safe_add(base.size.height, gap);
        let mut rules = base.rules;
        rules.push(InlineRule {
            origin: Point::new(Twip::ZERO, rule_y),
            size: Size::new(width, thickness),
            color,
        });
        let ascent = base.ascent;
        let height = safe_add(rule_y, thickness);
        MathBox {
            size: Size::new(width, height),
            ascent,
            descent: height - ascent,
            runs: base.runs,
            rules,
        }
    }
}

fn matrix_box(rows: Vec<Vec<MathBox>>, em: Twip) -> Option<MathBox> {
    let n_cols = rows.iter().map(|row| row.len()).max().unwrap_or(0);
    if rows.is_empty() || n_cols == 0 {
        return None;
    }
    let col_gap = Twip((em.raw() / 4).max(20));
    let row_gap = Twip((em.raw() / 6).max(12));
    let mut col_widths = vec![Twip::ZERO; n_cols];
    let mut row_ascent = Vec::with_capacity(rows.len());
    let mut row_descent = Vec::with_capacity(rows.len());
    for row in &rows {
        let mut ascent = Twip::ZERO;
        let mut descent = Twip::ZERO;
        for (c, cell) in row.iter().enumerate() {
            col_widths[c] = col_widths[c].max(cell.size.width);
            ascent = ascent.max(cell.ascent);
            descent = descent.max(cell.descent);
        }
        row_ascent.push(ascent);
        row_descent.push(descent);
    }
    let n_rows = rows.len();
    let mut runs = Vec::new();
    let mut rules = Vec::new();
    let mut y = Twip::ZERO;
    for (r, row) in rows.into_iter().enumerate() {
        let baseline = safe_add(y, row_ascent[r]);
        let mut x = Twip::ZERO;
        for (c, mut cell) in row.into_iter().enumerate() {
            let cell_x = safe_add(x, Twip((col_widths[c].raw() - cell.size.width.raw()) / 2));
            let cell_y = safe_add(baseline, Twip(-cell.ascent.raw()));
            translate_math_box(&mut cell, cell_x, cell_y);
            runs.append(&mut cell.runs);
            rules.append(&mut cell.rules);
            x = safe_add(x, safe_add(col_widths[c], col_gap));
        }
        y = safe_add(baseline, row_descent[r]);
        if r + 1 < n_rows {
            y = safe_add(y, row_gap);
        }
    }
    let total_height = y;
    let mut total_width = Twip::ZERO;
    for (c, width) in col_widths.iter().enumerate() {
        total_width = safe_add(total_width, *width);
        if c + 1 < n_cols {
            total_width = safe_add(total_width, col_gap);
        }
    }
    let (ascent, descent) = axis_centered(total_height, em);
    Some(MathBox {
        size: Size::new(total_width, total_height),
        ascent,
        descent,
        runs,
        rules,
    })
}

fn eqarray_box(rows: Vec<MathBox>, em: Twip) -> Option<MathBox> {
    if rows.is_empty() {
        return None;
    }
    let row_gap = Twip((em.raw() / 6).max(12));
    let width = rows
        .iter()
        .map(|row| row.size.width)
        .max()
        .unwrap_or(Twip::ZERO);
    let n_rows = rows.len();
    let mut runs = Vec::new();
    let mut rules = Vec::new();
    let mut y = Twip::ZERO;
    for (r, mut row) in rows.into_iter().enumerate() {
        let row_x = Twip((width.raw() - row.size.width.raw()) / 2);
        translate_math_box(&mut row, row_x, y);
        y = safe_add(y, row.size.height);
        runs.append(&mut row.runs);
        rules.append(&mut row.rules);
        if r + 1 < n_rows {
            y = safe_add(y, row_gap);
        }
    }
    let total_height = y;
    let (ascent, descent) = axis_centered(total_height, em);
    Some(MathBox {
        size: Size::new(width, total_height),
        ascent,
        descent,
        runs,
        rules,
    })
}

fn axis_centered(height: Twip, em: Twip) -> (Twip, Twip) {
    let axis = Twip((em.raw() / 4).max(0));
    let ascent = Twip(
        safe_add(Twip(height.raw() / 2), axis)
            .raw()
            .min(height.raw()),
    );
    (ascent, height - ascent)
}

fn shape_math_text(
    shaper: &dyn LineShaper,
    value: &str,
    base: &StyledRun<'_>,
    scale_permille: u16,
) -> Option<MathBox> {
    if value.is_empty() {
        return None;
    }
    let mut styled = base.clone();
    styled.text = Cow::Owned(value.to_owned());
    styled.size = Twip(
        (i64::from(base.size.raw()) * i64::from(scale_permille) / 1_000)
            .clamp(1, i64::from(MAX_MATH_LAYOUT_TWIPS)) as i32,
    );
    styled.baseline_shift = Twip::ZERO;
    let node = NodeId::from_parts(1, 1).expect("fixed valid math shaping id");
    let range = ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0));
    let layout = shaper.shape_paragraph(&[styled], tabs::unwrapped_constraints(), range);
    let line = layout.lines.first()?;
    let width = line
        .runs
        .iter()
        .map(|run| safe_add(run.origin.x, run_advance(run)))
        .max()
        .unwrap_or(Twip::ZERO);
    if width.raw() <= 0 || line.height.raw() <= 0 {
        return None;
    }
    let mut runs = line.runs.clone();
    for run in &mut runs {
        for glyph in &mut run.glyphs {
            glyph.cluster = 0;
        }
    }
    Some(MathBox {
        size: Size::new(width, line.height),
        ascent: line.ascent,
        descent: line.descent,
        runs,
        rules: Vec::new(),
    })
}

fn math_row(children: Vec<MathBox>) -> Option<MathBox> {
    if children.is_empty() {
        return None;
    }
    let ascent = children
        .iter()
        .map(|child| child.ascent)
        .max()
        .unwrap_or(Twip::ZERO);
    let descent = children
        .iter()
        .map(|child| child.descent)
        .max()
        .unwrap_or(Twip::ZERO);
    let height = safe_add(ascent, descent);
    let mut out = MathBox {
        size: Size::new(Twip::ZERO, height),
        ascent,
        descent,
        runs: Vec::new(),
        rules: Vec::new(),
    };
    let mut x = Twip::ZERO;
    for mut child in children {
        let y = ascent - child.ascent;
        translate_math_box(&mut child, x, y);
        out.runs.extend(child.runs);
        out.rules.extend(child.rules);
        x = safe_add(x, child.size.width);
    }
    out.size.width = x;
    Some(out)
}

fn fraction_box(
    mut numerator: MathBox,
    mut denominator: MathBox,
    color: [u8; 4],
    em: Twip,
) -> Option<MathBox> {
    let padding = Twip((em.raw() / 8).max(12));
    let gap = Twip((em.raw() / 10).max(10));
    let thickness = Twip((em.raw() / 24).max(8));
    let content_width = numerator.size.width.max(denominator.size.width);
    let width = safe_add(content_width, safe_add(padding, padding));
    let rule_y = safe_add(numerator.size.height, gap);
    let denominator_y = safe_add(rule_y, safe_add(thickness, gap));
    let height = safe_add(denominator_y, denominator.size.height);
    let numerator_x = Twip((width.raw() - numerator.size.width.raw()) / 2);
    let denominator_x = Twip((width.raw() - denominator.size.width.raw()) / 2);
    translate_math_box(&mut numerator, numerator_x, Twip::ZERO);
    translate_math_box(&mut denominator, denominator_x, denominator_y);
    let ascent = safe_add(rule_y, Twip(thickness.raw() / 2));
    Some(MathBox {
        size: Size::new(width, height),
        ascent,
        descent: height - ascent,
        runs: numerator.runs.into_iter().chain(denominator.runs).collect(),
        rules: numerator
            .rules
            .into_iter()
            .chain(denominator.rules)
            .chain(core::iter::once(InlineRule {
                origin: Point::new(padding, rule_y),
                size: Size::new(content_width, thickness),
                color,
            }))
            .collect(),
    })
}

fn script_box(
    mut base: MathBox,
    mut subscript: Option<MathBox>,
    mut superscript: Option<MathBox>,
    em: Twip,
) -> Option<MathBox> {
    let gap = Twip((em.raw() / 12).max(8));
    let sup_height = superscript
        .as_ref()
        .map_or(Twip::ZERO, |value| value.size.height);
    let ascent = base.ascent.max(safe_add(sup_height, gap));
    let base_y = ascent - base.ascent;
    let script_x = safe_add(base.size.width, gap);
    translate_math_box(&mut base, Twip::ZERO, base_y);
    let mut width = base.size.width;
    let mut height = safe_add(base_y, base.size.height);
    let mut runs = base.runs;
    let mut rules = base.rules;
    if let Some(superscript) = &mut superscript {
        translate_math_box(superscript, script_x, Twip::ZERO);
        width = width.max(safe_add(script_x, superscript.size.width));
        height = height.max(superscript.size.height);
        runs.append(&mut superscript.runs);
        rules.append(&mut superscript.rules);
    }
    if let Some(subscript) = &mut subscript {
        let y = safe_add(ascent, gap);
        translate_math_box(subscript, script_x, y);
        width = width.max(safe_add(script_x, subscript.size.width));
        height = height.max(safe_add(y, subscript.size.height));
        runs.append(&mut subscript.runs);
        rules.append(&mut subscript.rules);
    }
    Some(MathBox {
        size: Size::new(width, height),
        ascent,
        descent: height - ascent,
        runs,
        rules,
    })
}

fn pre_script_box(
    mut base: MathBox,
    mut subscript: Option<MathBox>,
    mut superscript: Option<MathBox>,
    em: Twip,
) -> Option<MathBox> {
    let gap = Twip((em.raw() / 12).max(8));
    let sup_height = superscript
        .as_ref()
        .map_or(Twip::ZERO, |value| value.size.height);
    let ascent = base.ascent.max(safe_add(sup_height, gap));
    let base_y = ascent - base.ascent;
    let script_width = superscript
        .as_ref()
        .map_or(Twip::ZERO, |value| value.size.width)
        .max(
            subscript
                .as_ref()
                .map_or(Twip::ZERO, |value| value.size.width),
        );
    translate_math_box(&mut base, script_width, base_y);
    let mut width = safe_add(script_width, base.size.width);
    let mut height = safe_add(base_y, base.size.height);
    let mut runs = base.runs;
    let mut rules = base.rules;
    if let Some(superscript) = &mut superscript {
        translate_math_box(superscript, Twip::ZERO, Twip::ZERO);
        width = width.max(superscript.size.width);
        height = height.max(superscript.size.height);
        runs.append(&mut superscript.runs);
        rules.append(&mut superscript.rules);
    }
    if let Some(subscript) = &mut subscript {
        let y = safe_add(ascent, gap);
        translate_math_box(subscript, Twip::ZERO, y);
        width = width.max(subscript.size.width);
        height = height.max(safe_add(y, subscript.size.height));
        runs.append(&mut subscript.runs);
        rules.append(&mut subscript.rules);
    }
    Some(MathBox {
        size: Size::new(width, height),
        ascent,
        descent: height - ascent,
        runs,
        rules,
    })
}

fn radical_box(
    shaper: &dyn LineShaper,
    mut degree: Option<MathBox>,
    mut radicand: MathBox,
    base: &StyledRun<'_>,
    scale_permille: u16,
) -> Option<MathBox> {
    let mut radical = shape_math_text(shaper, "√", base, scale_permille)?;
    let gap = Twip((base.size.raw() / 16).max(8));
    let thickness = Twip((base.size.raw() / 24).max(8));
    let degree_width = degree
        .as_ref()
        .map_or(Twip::ZERO, |value| Twip(value.size.width.raw() / 2));
    let radical_x = degree_width;
    let radicand_x = safe_add(radical_x, radical.size.width);
    let ascent = safe_add(
        radical.ascent.max(radicand.ascent),
        safe_add(gap, thickness),
    );
    let radical_y = ascent - radical.ascent;
    let radicand_y = ascent - radicand.ascent;
    translate_math_box(&mut radical, radical_x, radical_y);
    translate_math_box(&mut radicand, radicand_x, radicand_y);
    let width = safe_add(radicand_x, radicand.size.width);
    let mut height = safe_add(ascent, radical.descent.max(radicand.descent));
    let mut runs: Vec<_> = radical.runs.into_iter().chain(radicand.runs).collect();
    let mut rules: Vec<_> = radical.rules.into_iter().chain(radicand.rules).collect();
    rules.push(InlineRule {
        origin: Point::new(radicand_x, Twip((radicand_y.raw() - gap.raw()).max(0))),
        size: Size::new(radicand.size.width, thickness),
        color: base.color,
    });
    if let Some(degree) = &mut degree {
        translate_math_box(degree, Twip::ZERO, Twip::ZERO);
        height = height.max(degree.size.height);
        runs.append(&mut degree.runs);
        rules.append(&mut degree.rules);
    }
    Some(MathBox {
        size: Size::new(width, height),
        ascent,
        descent: height - ascent,
        runs,
        rules,
    })
}

fn translate_math_box(math: &mut MathBox, x: Twip, y: Twip) {
    for run in &mut math.runs {
        run.origin = Point::new(safe_add(run.origin.x, x), safe_add(run.origin.y, y));
    }
    for rule in &mut math.rules {
        rule.origin = Point::new(safe_add(rule.origin.x, x), safe_add(rule.origin.y, y));
    }
}

fn scaled_permille(scale: u16, factor: u16) -> u16 {
    (u32::from(scale) * u32::from(factor) / 1_000).clamp(250, 1_000) as u16
}

fn safe_add(left: Twip, right: Twip) -> Twip {
    Twip((i64::from(left.raw()) + i64::from(right.raw())).clamp(
        -i64::from(MAX_MATH_LAYOUT_TWIPS),
        i64::from(MAX_MATH_LAYOUT_TWIPS),
    ) as i32)
}

#[must_use]
pub(crate) fn shape_field_run(
    shaper: &dyn LineShaper,
    value: &str,
    style: FieldStyle,
    origin: Point,
    anchor: FieldAnchor,
) -> FieldRunShape {
    let styled = StyledRun {
        text: value.into(),
        requested_family: None,
        requested_family_kind: None,
        font: style.font,
        size: style.size,
        character_scale_percent: style.character_scale_percent,
        bold: style.bold,
        italic: style.italic,
        letter_spacing: style.letter_spacing,
        color: style.color,
        decoration: style.decoration,
        highlight: None,
        shading: None,
        baseline_shift: Twip::ZERO,
    };
    let probe_node = NodeId::from_parts(1, 1).expect("1/1 is a valid node id");
    let dummy = ModelRange::new(ModelPos::new(probe_node, 0), ModelPos::new(probe_node, 0));
    let layout = shaper.shape_paragraph(&[styled], tabs::unwrapped_constraints(), dummy);
    let mut glyphs: Vec<Glyph> = Vec::new();
    let (mut ascent, mut descent) = (Twip::ZERO, Twip::ZERO);
    let mut font = style.font;
    if let Some(line) = layout.lines.first() {
        ascent = line.ascent;
        descent = line.descent;
        if let Some(run) = line.runs.first() {
            font = run.font;
        }
        for run in &line.runs {
            for g in &run.glyphs {
                glyphs.push(Glyph {
                    id: g.id,
                    advance: g.advance,
                    cluster: anchor.cluster_for(g.cluster),
                    is_whitespace: g.is_whitespace,
                });
            }
        }
    }
    let advance = glyphs.iter().fold(Twip::ZERO, |a, g| a + g.advance);
    FieldRunShape {
        run: GlyphRun {
            is_marker: false,
            is_leader: false,
            node: anchor.node,
            font,
            size: style.size,
            ascent,
            descent,
            character_scale_percent: style.character_scale_percent,
            color: style.color,
            origin,
            bidi_level: 0,
            decoration: style.decoration,
            highlight: None,
            shading: None,
            glyphs,
        },
        ascent,
        descent,
        advance,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FieldAnchor {
    node: Option<NodeId>,
    base: u32,
    literal: bool,
}

impl FieldAnchor {
    pub(crate) fn literal(node: NodeId, base: u32) -> Self {
        Self {
            node: Some(node),
            base,
            literal: true,
        }
    }

    pub(crate) fn atomic(base: u32) -> Self {
        Self {
            node: None,
            base,
            literal: false,
        }
    }

    fn cluster_for(self, local: u32) -> u32 {
        if self.literal {
            self.base.saturating_add(local)
        } else {
            self.base
        }
    }
}

pub(crate) struct FieldRunShape {
    pub run: GlyphRun,
    pub ascent: Twip,
    pub descent: Twip,
    pub advance: Twip,
}

fn run_advance(run: &GlyphRun) -> Twip {
    run.glyphs.iter().fold(Twip::ZERO, |a, g| a + g.advance)
}

struct FieldedSegment {
    runs: Vec<GlyphRun>,
    fields: Vec<FieldPiece>,
    width: Twip,
    ascent: Twip,
    descent: Twip,
    end_byte: u32,
}

struct FieldPiece {
    run: usize,
    kind: FieldKind,
    style: FieldStyle,
    value: String,
}

fn shape_fielded_paragraph(
    shaper: &dyn LineShaper,
    items: &[FlowItem<'_>],
    tab_stops: &[TabStop],
    default_tab: Twip,
    constraints: LineConstraints,
    range: ModelRange,
) -> LineLayout {
    let ctx = FieldedCtx {
        shaper,
        node: range.start.node,
        tab_stops,
        default_tab,
        constraints,
    };
    let bars: Vec<Twip> = tab_stops
        .iter()
        .filter(|t| t.alignment == TabAlignment::Bar)
        .map(|t| Twip(t.position_twips))
        .collect();

    let mut blocks: Vec<(Vec<&FlowItem<'_>>, Option<BreakKind>)> = Vec::new();
    let mut current: Vec<&FlowItem<'_>> = Vec::new();
    for item in items {
        match item {
            FlowItem::Break(kind) => {
                blocks.push((std::mem::take(&mut current), Some(*kind)));
            }
            other => current.push(other),
        }
    }
    blocks.push((current, None));

    let mut out: Vec<Line> = Vec::new();
    let mut cursor_y = Twip::ZERO;
    let last = blocks.len().saturating_sub(1);
    let mut base = range.start.offset;
    for (bi, (block_items, trailing)) in blocks.iter().enumerate() {
        let first_line_indent = if bi == 0 {
            constraints.first_line_indent
        } else {
            Twip::ZERO
        };
        let mut line = layout_fielded_line(&ctx, block_items, first_line_indent, base);
        base = line.range.end.offset + u32::from(trailing.is_some());
        for run in &mut line.runs {
            run.origin.y = run.origin.y + cursor_y;
        }
        line.bars = bars.clone();
        match trailing {
            Some(kind) => {
                line.line_break = match kind {
                    BreakKind::Line => LineBreak::Hard,
                    BreakKind::Page => LineBreak::Page,
                    BreakKind::Column => LineBreak::Column,
                };
                line.page_break_after = matches!(kind, BreakKind::Page | BreakKind::Column);
            }
            None if bi == last => line.line_break = LineBreak::ParagraphEnd,
            None => line.line_break = LineBreak::Hard,
        }
        cursor_y = cursor_y + line.height;
        out.push(line);
    }
    LineLayout { lines: out }
}

struct FieldedCtx<'a> {
    shaper: &'a dyn LineShaper,
    node: NodeId,
    tab_stops: &'a [TabStop],
    default_tab: Twip,
    constraints: LineConstraints,
}

fn layout_fielded_line(
    ctx: &FieldedCtx<'_>,
    items: &[&FlowItem<'_>],
    first_line_indent: Twip,
    base: u32,
) -> Line {
    let shaper = ctx.shaper;
    let node = ctx.node;
    let tab_stops = ctx.tab_stops;
    let default_tab = ctx.default_tab;
    let constraints = ctx.constraints;
    let mut segments: Vec<Vec<&FlowItem<'_>>> = vec![Vec::new()];
    let mut tabs = Vec::new();
    let mut tab_bytes: Vec<u32> = Vec::new();
    for item in items {
        match item {
            FlowItem::Tab => {
                tabs.push(tabs::TabKind::Ordinary);
                tab_bytes.push(item.model_bytes());
                segments.push(Vec::new());
            }
            FlowItem::PositionalTab {
                alignment,
                relative_to,
                leader,
            } => {
                tabs.push(tabs::TabKind::Positional {
                    alignment: *alignment,
                    relative_to: *relative_to,
                    leader: *leader,
                });
                tab_bytes.push(item.model_bytes());
                segments.push(Vec::new());
            }
            _ => segments.last_mut().expect("non-empty").push(item),
        }
    }
    let has_tab = segments.len() > 1;
    let mut byte = base;
    let measured: Vec<FieldedSegment> = segments
        .iter()
        .enumerate()
        .map(|(index, seg)| {
            if index > 0 {
                byte = byte.saturating_add(tab_bytes[index - 1]);
            }
            let m = measure_fielded_segment(shaper, node, seg, byte);
            byte = m.end_byte;
            m
        })
        .collect();
    let end_byte = byte;

    let ascent = measured
        .iter()
        .map(|s| s.ascent)
        .max()
        .unwrap_or(Twip::ZERO);
    let descent = measured
        .iter()
        .map(|s| s.descent)
        .max()
        .unwrap_or(Twip::ZERO);
    let baseline = ascent;

    let mut runs: Vec<GlyphRun> = Vec::new();
    let mut fields: Vec<FieldMarker> = Vec::new();
    let mut tab_extents: Vec<TabExtent> = Vec::new();
    let mut pen = first_line_indent.raw().max(0);

    for (i, seg) in measured.iter().enumerate() {
        let left = if i == 0 {
            pen
        } else {
            let stop = tabs::resolve_stop(tabs[i - 1], pen, tab_stops, default_tab, constraints);
            let mut l = match stop.alignment {
                TabAlignment::Start | TabAlignment::Bar | TabAlignment::Clear => stop.position,
                TabAlignment::End | TabAlignment::Decimal => stop.position - seg.width.raw(),
                TabAlignment::Center => stop.position - seg.width.raw() / 2,
            };
            if l < pen {
                l = pen;
            }
            tab_extents.push(TabExtent {
                start: Twip(pen),
                end: Twip(l),
            });
            l
        };
        place_segment(seg, Twip(left), baseline, &mut runs, &mut fields);
        pen = left + seg.width.raw();
    }

    if !has_tab {
        let width = pen - first_line_indent.raw().max(0);
        let slack = constraints.max_width.raw() - width;
        let offset = match constraints.alignment {
            TextAlignment::Center => slack / 2,
            TextAlignment::End => slack,
            TextAlignment::Start | TextAlignment::Justify => 0,
        };
        if offset > 0 {
            for run in &mut runs {
                run.origin.x = run.origin.x + Twip(offset);
            }
            for field in &mut fields {
                field.base_x = field.base_x + Twip(offset);
            }
        }
    }

    let natural = ascent + descent;
    let line_box = crate::docs::layout::shape::apply_line_rule(
        ascent,
        descent,
        natural,
        &constraints,
        Twip::ZERO,
    );
    let (ascent, descent, height) = (line_box.ascent, line_box.descent, line_box.height);
    let baseline_delta = line_box.baseline - baseline;
    if baseline_delta != Twip::ZERO {
        for run in &mut runs {
            run.origin.y = run.origin.y + baseline_delta;
        }
    }
    Line {
        runs,
        ascent,
        descent,
        height,
        clip: constraints.line_exact.is_some(),
        range: ModelRange::new(ModelPos::new(node, base), ModelPos::new(node, end_byte)),
        line_break: LineBreak::ParagraphEnd,
        page_break_after: false,
        bars: Vec::new(),
        images: Vec::new(),
        fields,
        notes: Vec::new(),
        text_boxes: Vec::new(),
        rules: Vec::new(),
        tab_extents,
        charts: Vec::new(),
    }
}

fn place_segment(
    seg: &FieldedSegment,
    left: Twip,
    baseline: Twip,
    runs: &mut Vec<GlyphRun>,
    fields: &mut Vec<FieldMarker>,
) {
    let base_index = runs.len();
    for run in &seg.runs {
        let mut placed = run.clone();
        placed.origin = Point::new(run.origin.x + left, baseline);
        runs.push(placed);
    }
    for piece in &seg.fields {
        let run_idx = base_index + piece.run;
        fields.push(FieldMarker {
            kind: piece.kind,
            run: run_idx as u32,
            base_x: runs[run_idx].origin.x,
            style: piece.style,
            value: piece.value.clone(),
        });
    }
}

fn measure_fielded_segment(
    shaper: &dyn LineShaper,
    node: NodeId,
    seg: &[&FlowItem<'_>],
    base: u32,
) -> FieldedSegment {
    let mut runs: Vec<GlyphRun> = Vec::new();
    let mut fields: Vec<FieldPiece> = Vec::new();
    let mut pen = 0i32;
    let mut ascent = Twip::ZERO;
    let mut descent = Twip::ZERO;
    let mut byte = base;

    let mut i = 0;
    while i < seg.len() {
        match seg[i] {
            FlowItem::Field {
                kind,
                value,
                style,
                model_len,
            } => {
                let anchor = if *model_len == value.len() as u32 {
                    FieldAnchor::literal(node, byte)
                } else {
                    FieldAnchor::atomic(byte)
                };
                let shape = shape_field_run(
                    shaper,
                    value,
                    *style,
                    Point::new(Twip(pen), Twip::ZERO),
                    anchor,
                );
                ascent = ascent.max(shape.ascent);
                descent = descent.max(shape.descent);
                let idx = runs.len();
                runs.push(shape.run);
                fields.push(FieldPiece {
                    run: idx,
                    kind: *kind,
                    style: *style,
                    value: value.clone(),
                });
                pen += shape.advance.raw();
                byte = byte.saturating_add(*model_len);
                i += 1;
            }
            FlowItem::Run(_) => {
                let start = i;
                while i < seg.len() && matches!(seg[i], FlowItem::Run(_)) {
                    i += 1;
                }
                let styled: Vec<StyledRun<'_>> = seg[start..i]
                    .iter()
                    .filter_map(|it| match it {
                        FlowItem::Run(r) => Some(r.clone()),
                        _ => None,
                    })
                    .collect();
                let group_len: u32 = styled.iter().map(|r| r.text.len() as u32).sum();
                let range = ModelRange::new(ModelPos::new(node, byte), ModelPos::new(node, byte));
                let layout = shaper.shape_paragraph(&styled, tabs::unwrapped_constraints(), range);
                if let Some(line) = layout.lines.first() {
                    ascent = ascent.max(line.ascent);
                    descent = descent.max(line.descent);
                    let mut group_w = 0i32;
                    for r in &line.runs {
                        let end = r.origin.x.raw() + run_advance(r).raw();
                        group_w = group_w.max(end);
                        let mut placed = r.clone();
                        placed.origin = Point::new(r.origin.x + Twip(pen), Twip::ZERO);
                        runs.push(placed);
                    }
                    pen += group_w;
                }
                byte = byte.saturating_add(group_len);
            }
            _ => i += 1,
        }
    }

    FieldedSegment {
        runs,
        fields,
        width: Twip(pen),
        ascent,
        descent,
        end_byte: byte,
    }
}

fn styled_run<'a>(text: &'a str, properties: &RunProperties, ctx: &mut FlowCtx) -> StyledRun<'a> {
    let effective =
        ctx.cascade
            .resolve_run_in_table(ctx.para_style, properties, ctx.table_style.as_ref());
    build_styled_run(text, &effective, ctx)
}

fn styled_owned_run(
    text: String,
    properties: &RunProperties,
    ctx: &mut FlowCtx,
) -> StyledRun<'static> {
    let effective =
        ctx.cascade
            .resolve_run_in_table(ctx.para_style, properties, ctx.table_style.as_ref());
    let (size, baseline_shift) = scaled_run_metrics(&effective, ctx.text_scale);
    let text = case_transform(&text, &effective).into_owned();
    let bold = effective.bold.unwrap_or(false);
    let italic = effective.italic.unwrap_or(false);
    let family = requested_family(&effective, ctx.scheme);
    let kind = declared_kind(family.as_deref(), ctx);
    StyledRun {
        font: resolve_font(&text, &effective, bold, italic, ctx),
        requested_family: family.map(Cow::Owned),
        requested_family_kind: kind,
        text: Cow::Owned(text),
        size,
        character_scale_percent: effective.character_scale_percent.unwrap_or(100),
        bold,
        italic,
        letter_spacing: scale_twip(
            effective.character_spacing_twips.map_or(Twip::ZERO, Twip),
            ctx.text_scale,
        ),
        color: text_color(&effective, ctx.palette),
        decoration: run_decoration(&effective, ctx.palette),
        highlight: effective.highlight.and_then(highlight_rgba),
        shading: shading_rgba(&effective.shading, ctx.palette),
        baseline_shift,
    }
}

fn build_styled_run<'a>(
    text: &'a str,
    properties: &RunProperties,
    ctx: &mut FlowCtx,
) -> StyledRun<'a> {
    let (size, baseline_shift) = scaled_run_metrics(properties, ctx.text_scale);
    let text = case_transform(text, properties);
    let bold = properties.bold.unwrap_or(false);
    let italic = properties.italic.unwrap_or(false);
    let family = requested_family(properties, ctx.scheme);
    let kind = declared_kind(family.as_deref(), ctx);
    StyledRun {
        font: resolve_font(text.as_ref(), properties, bold, italic, ctx),
        requested_family: family.map(Cow::Owned),
        requested_family_kind: kind,
        text,
        size,
        character_scale_percent: properties.character_scale_percent.unwrap_or(100),
        bold,
        italic,
        letter_spacing: scale_twip(
            properties.character_spacing_twips.map_or(Twip::ZERO, Twip),
            ctx.text_scale,
        ),
        color: text_color(properties, ctx.palette),
        decoration: run_decoration(properties, ctx.palette),
        highlight: properties.highlight.and_then(highlight_rgba),
        shading: shading_rgba(&properties.shading, ctx.palette),
        baseline_shift,
    }
}

fn sdt_checkbox_glyph_run(sdt: &InlineSdt, ctx: &mut FlowCtx) -> Option<StyledRun<'static>> {
    let Some(SdtControlData::Checkbox(checkbox)) = sdt.properties.data.as_ref() else {
        return None;
    };
    let [InlineNode::Run(cached)] = sdt.inlines.as_slice() else {
        return None;
    };
    let state = if checkbox.checked {
        checkbox.checked_state.as_ref()
    } else {
        checkbox.unchecked_state.as_ref()
    }?;
    let code = u32::from_str_radix(state.val.trim(), 16).ok()?;
    let symbol = Symbol {
        id: cached.id,
        font: state.font.clone().unwrap_or_default(),
        char: code,
        properties: cached.properties.clone(),
    };
    Some(symbol_glyph_run(&symbol, ctx))
}

fn symbol_glyph_run(symbol: &Symbol, ctx: &mut FlowCtx) -> StyledRun<'static> {
    let glyph = crate::docs::layout::symbol_map::resolve_symbol(&symbol.font, symbol.char);
    let effective = ctx.cascade.resolve_run_in_table(
        ctx.para_style,
        &symbol.properties,
        ctx.table_style.as_ref(),
    );
    let (size, baseline_shift) = scaled_run_metrics(&effective, ctx.text_scale);
    let bold = effective.bold.unwrap_or(false);
    let italic = effective.italic.unwrap_or(false);
    let text = glyph.to_string();
    let font = resolve_font(&text, &effective, bold, italic, ctx);
    let family = requested_family(&effective, ctx.scheme);
    let kind = declared_kind(family.as_deref(), ctx);
    StyledRun {
        font,
        requested_family: family.map(Cow::Owned),
        requested_family_kind: kind,
        text: Cow::Owned(text),
        size,
        character_scale_percent: effective.character_scale_percent.unwrap_or(100),
        bold,
        italic,
        letter_spacing: scale_twip(
            effective.character_spacing_twips.map_or(Twip::ZERO, Twip),
            ctx.text_scale,
        ),
        color: text_color(&effective, ctx.palette),
        decoration: run_decoration(&effective, ctx.palette),
        highlight: effective.highlight.and_then(highlight_rgba),
        shading: shading_rgba(&effective.shading, ctx.palette),
        baseline_shift,
    }
}

pub(crate) fn map_marker_glyphs(text: &str, family: Option<&str>) -> (String, bool) {
    let Some(family) = family else {
        return (text.to_owned(), false);
    };
    let mut out = String::with_capacity(text.len());
    let mut remapped = false;
    for ch in text.chars() {
        match crate::docs::layout::symbol_map::map_symbol(family, ch as u32) {
            Some(glyph) => {
                out.push(glyph);
                remapped = true;
            }
            None => out.push(ch),
        }
    }
    (out, remapped)
}

fn bullet_scale(marker_text: &str) -> Option<f32> {
    let mut chars = marker_text.trim().chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    matches!(
        first,
        '\u{25CF}' | '\u{25CB}' | '\u{25A0}' | '\u{25A1}' | '\u{25C6}' | '\u{25CA}'
    )
    .then_some(0.62)
}

fn run_metrics(properties: &RunProperties) -> (Twip, Twip) {
    run_metrics_with_base(properties, properties.size_half_points)
}

fn run_metrics_with_base(
    properties: &RunProperties,
    base_half_points: Option<u32>,
) -> (Twip, Twip) {
    let base = base_half_points.map_or(Twip::from_points(11), |hp| Twip(hp as i32 * 10));
    let (size, mut shift) = match properties.vertical_alignment {
        Some(VerticalAlignment::Superscript) => (Twip(base.raw() * 2 / 3), Twip(base.raw() / 3)),
        Some(VerticalAlignment::Subscript) => (Twip(base.raw() * 2 / 3), Twip(-base.raw() / 6)),
        Some(VerticalAlignment::Baseline) | None => (base, Twip::ZERO),
    };
    if let Some(hp) = properties.position_half_points {
        shift = Twip(shift.raw() + hp * 10);
    }
    (size, shift)
}

fn scaled_run_metrics(properties: &RunProperties, scale: u32) -> (Twip, Twip) {
    let (size, shift) = run_metrics(properties);
    let size = scale_twip(size, scale).max(Twip(1));
    (size, scale_twip(shift, scale))
}

fn scale_twip(value: Twip, scale: u32) -> Twip {
    let scaled = i64::from(value.raw()).saturating_mul(i64::from(scale)) / 100_000;
    Twip(scaled.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

fn case_transform<'a>(text: &'a str, properties: &RunProperties) -> Cow<'a, str> {
    if properties.all_caps == Some(true) || properties.small_caps == Some(true) {
        Cow::Owned(text.to_uppercase())
    } else {
        Cow::Borrowed(text)
    }
}

fn push_styled_runs<'a>(
    text: &'a str,
    properties: &RunProperties,
    ctx: &mut FlowCtx,
    out: &mut Vec<StyledRun<'a>>,
) {
    let effective =
        ctx.cascade
            .resolve_run_in_table(ctx.para_style, properties, ctx.table_style.as_ref());
    if effective.hidden == Some(true) {
        return;
    }
    if effective.small_caps == Some(true) {
        push_small_caps_runs(text, &effective, ctx, out);
    } else if has_per_script_formatting(&effective) {
        for (span, slot) in script::partition_by_slot(text, effective.font_hint) {
            out.push(build_script_run(span, &effective, slot, ctx));
        }
    } else {
        out.push(build_styled_run(text, &effective, ctx));
    }
}

fn has_per_script_formatting(properties: &RunProperties) -> bool {
    properties.font_ref_east_asia.is_some()
        || properties.font_ref_cs.is_some()
        || properties.bold_complex.is_some()
        || properties.italic_complex.is_some()
        || properties.size_complex_half_points.is_some()
        || matches!(
            properties.font_hint,
            Some(RunFontHint::EastAsia | RunFontHint::Cs)
        )
}

fn build_script_run<'a>(
    text: &'a str,
    properties: &RunProperties,
    slot: ScriptSlot,
    ctx: &mut FlowCtx,
) -> StyledRun<'a> {
    let base_half_points = match slot {
        ScriptSlot::ComplexScript => properties
            .size_complex_half_points
            .or(properties.size_half_points),
        ScriptSlot::EastAsia | ScriptSlot::Default => properties.size_half_points,
    };
    let (raw_size, raw_shift) = run_metrics_with_base(properties, base_half_points);
    let size = scale_twip(raw_size, ctx.text_scale).max(Twip(1));
    let baseline_shift = scale_twip(raw_shift, ctx.text_scale);
    let (bold, italic) = match slot {
        ScriptSlot::ComplexScript => (
            properties.bold_complex.or(properties.bold).unwrap_or(false),
            properties
                .italic_complex
                .or(properties.italic)
                .unwrap_or(false),
        ),
        ScriptSlot::EastAsia | ScriptSlot::Default => (
            properties.bold.unwrap_or(false),
            properties.italic.unwrap_or(false),
        ),
    };
    let text = case_transform(text, properties);
    let family = requested_font_family_for(properties, ctx.scheme, slot);
    let kind = declared_kind(family.as_deref(), ctx);
    StyledRun {
        font: resolve_font_family(text.as_ref(), family.clone(), bold, italic, ctx),
        requested_family: family.map(Cow::Owned),
        requested_family_kind: kind,
        text,
        size,
        character_scale_percent: properties.character_scale_percent.unwrap_or(100),
        bold,
        italic,
        letter_spacing: scale_twip(
            properties.character_spacing_twips.map_or(Twip::ZERO, Twip),
            ctx.text_scale,
        ),
        color: text_color(properties, ctx.palette),
        decoration: run_decoration(properties, ctx.palette),
        highlight: properties.highlight.and_then(highlight_rgba),
        shading: shading_rgba(&properties.shading, ctx.palette),
        baseline_shift,
    }
}

fn push_small_caps_runs<'a>(
    text: &str,
    properties: &RunProperties,
    ctx: &mut FlowCtx,
    out: &mut Vec<StyledRun<'a>>,
) {
    let (base, baseline_shift) = scaled_run_metrics(properties, ctx.text_scale);
    let bold = properties.bold.unwrap_or(false);
    let italic = properties.italic.unwrap_or(false);
    let letter_spacing = scale_twip(
        properties.character_spacing_twips.map_or(Twip::ZERO, Twip),
        ctx.text_scale,
    );
    let color = text_color(properties, ctx.palette);
    let decoration = run_decoration(properties, ctx.palette);
    let highlight = properties.highlight.and_then(highlight_rgba);
    let shading = shading_rgba(&properties.shading, ctx.palette);
    let family = requested_family(properties, ctx.scheme);
    let kind = declared_kind(family.as_deref(), ctx);
    for (span, was_lower) in small_caps_spans(text) {
        let size = if was_lower {
            Twip(base.raw() * 3 / 4)
        } else {
            base
        };
        let upper = span.to_uppercase();
        let font = resolve_font(&upper, properties, bold, italic, ctx);
        out.push(StyledRun {
            text: Cow::Owned(upper),
            requested_family: family.clone().map(Cow::Owned),
            requested_family_kind: kind,
            font,
            size,
            character_scale_percent: properties.character_scale_percent.unwrap_or(100),
            bold,
            italic,
            letter_spacing,
            color,
            decoration,
            highlight,
            shading,
            baseline_shift,
        });
    }
}

fn small_caps_spans(text: &str) -> Vec<(&str, bool)> {
    let mut spans = Vec::new();
    let mut start = 0;
    let mut group: Option<bool> = None;
    for (i, ch) in text.char_indices() {
        let lower = ch.is_lowercase();
        match group {
            Some(g) if g == lower => {}
            Some(g) => {
                spans.push((&text[start..i], g));
                start = i;
            }
            None => {}
        }
        group = Some(lower);
    }
    if let Some(g) = group {
        spans.push((&text[start..], g));
    }
    spans
}

fn run_decoration(properties: &RunProperties, palette: Option<&ResolvedPalette>) -> Decoration {
    Decoration {
        effects: crate::docs::layout::text::GlyphEffects {
            outline: properties.outline.unwrap_or(false),
            shadow: properties.shadow.unwrap_or(false),
            emboss: properties.emboss.unwrap_or(false),
            imprint: properties.imprint.unwrap_or(false),
            ..crate::docs::layout::text::GlyphEffects::default()
        },
        kerning_half_points: properties.kerning_half_points,
        ligatures: properties.ligatures,
        underline: properties.underline.unwrap_or(false),
        strikethrough: properties.strike.unwrap_or(false),
        double_strike: properties.double_strike.unwrap_or(false),
        underline_color: properties.underline_color.map(|c| [c.r, c.g, c.b, 255]),
        underline_style: properties.underline_style.unwrap_or_default(),
        emphasis: properties
            .emphasis
            .filter(|mark| *mark != EmphasisMark::None),
        border: resolve_edge(&[properties.border.as_ref()], palette),
    }
}

pub(crate) fn text_color(properties: &RunProperties, palette: Option<&ResolvedPalette>) -> [u8; 4] {
    let mut color = run_color(properties.color, palette);
    if properties.no_text_fill == Some(true) {
        color[3] = 0;
    }
    color
}

pub(crate) fn run_color(color: Option<Color>, palette: Option<&ResolvedPalette>) -> [u8; 4] {
    match color {
        Some(Color::Rgb(rgb)) => [rgb.r, rgb.g, rgb.b, 255],
        Some(Color::Auto) => [0, 0, 0, 255],
        Some(Color::Theme(theme)) => match palette {
            Some(palette) => apply_tint_shade(
                palette.slot(theme.slot),
                theme.theme_tint.map(tint_shade_factor),
                theme.theme_shade.map(tint_shade_factor),
            ),
            None => [0, 0, 0, 255],
        },
        None => [0, 0, 0, 255],
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ResolvedPalette {
    slots: [[u8; 4]; 12],
}

impl ResolvedPalette {
    pub(crate) fn slot(&self, slot: ThemeColorRef) -> [u8; 4] {
        self.slots[theme_slot_index(slot)]
    }
}

fn theme_slot_index(slot: ThemeColorRef) -> usize {
    match slot {
        ThemeColorRef::Dark1 => 0,
        ThemeColorRef::Light1 => 1,
        ThemeColorRef::Dark2 => 2,
        ThemeColorRef::Light2 => 3,
        ThemeColorRef::Accent1 => 4,
        ThemeColorRef::Accent2 => 5,
        ThemeColorRef::Accent3 => 6,
        ThemeColorRef::Accent4 => 7,
        ThemeColorRef::Accent5 => 8,
        ThemeColorRef::Accent6 => 9,
        ThemeColorRef::Hyperlink => 10,
        ThemeColorRef::FollowedHyperlink => 11,
    }
}

pub(crate) const OFFICE_PALETTE: ResolvedPalette = ResolvedPalette {
    slots: [
        [0x00, 0x00, 0x00, 0xFF],
        [0xFF, 0xFF, 0xFF, 0xFF],
        [0x44, 0x54, 0x6A, 0xFF],
        [0xE7, 0xE6, 0xE6, 0xFF],
        [0x44, 0x72, 0xC4, 0xFF],
        [0xED, 0x7D, 0x31, 0xFF],
        [0xA5, 0xA5, 0xA5, 0xFF],
        [0xFF, 0xC0, 0x00, 0xFF],
        [0x5B, 0x9B, 0xD5, 0xFF],
        [0x70, 0xAD, 0x47, 0xFF],
        [0x05, 0x63, 0xC1, 0xFF],
        [0x95, 0x4F, 0x72, 0xFF],
    ],
};

#[must_use]
pub fn chart_color_rgba(
    definitions: &crate::docs::model::v1::Definitions,
    color: Color,
) -> [u8; 4] {
    let resolved = definitions.color_scheme.as_ref().map(resolve_palette);
    run_color(Some(color), resolved.as_ref().or(Some(&OFFICE_PALETTE)))
}

pub(crate) fn resolve_palette(scheme: &ColorScheme) -> ResolvedPalette {
    ResolvedPalette {
        slots: [
            resolve_scheme_color(&scheme.dark1),
            resolve_scheme_color(&scheme.light1),
            resolve_scheme_color(&scheme.dark2),
            resolve_scheme_color(&scheme.light2),
            resolve_scheme_color(&scheme.accent1),
            resolve_scheme_color(&scheme.accent2),
            resolve_scheme_color(&scheme.accent3),
            resolve_scheme_color(&scheme.accent4),
            resolve_scheme_color(&scheme.accent5),
            resolve_scheme_color(&scheme.accent6),
            resolve_scheme_color(&scheme.hyperlink),
            resolve_scheme_color(&scheme.followed_hyperlink),
        ],
    }
}

fn resolve_scheme_color(color: &SchemeColor) -> [u8; 4] {
    match color {
        SchemeColor::Srgb(rgb) => [rgb.r, rgb.g, rgb.b, 255],
        SchemeColor::System(sys) => match sys.last_color {
            Some(rgb) => [rgb.r, rgb.g, rgb.b, 255],
            None => default_system_color(&sys.value),
        },
    }
}

fn default_system_color(value: &str) -> [u8; 4] {
    match value {
        "window" | "background" | "btnFace" | "menu" | "3dLight" => [255, 255, 255, 255],
        _ => [0, 0, 0, 255],
    }
}

fn tint_shade_factor(byte: u8) -> f32 {
    f32::from(byte) / 255.0
}

fn apply_tint_shade(rgb: [u8; 4], tint: Option<f32>, shade: Option<f32>) -> [u8; 4] {
    let adjust = |c: u8| -> u8 {
        let mut v = f32::from(c);
        if let Some(t) = tint {
            let t = t.clamp(0.0, 1.0);
            v = v * t + 255.0 * (1.0 - t);
        }
        if let Some(s) = shade {
            v *= s.clamp(0.0, 1.0);
        }
        v.round().clamp(0.0, 255.0) as u8
    };
    [adjust(rgb[0]), adjust(rgb[1]), adjust(rgb[2]), rgb[3]]
}

fn resolve_font(
    text: &str,
    properties: &RunProperties,
    bold: bool,
    italic: bool,
    ctx: &mut FlowCtx,
) -> FontId {
    resolve_font_family(
        text,
        requested_family(properties, ctx.scheme),
        bold,
        italic,
        ctx,
    )
}

fn resolve_font_family(
    text: &str,
    family: Option<String>,
    bold: bool,
    italic: bool,
    ctx: &mut FlowCtx,
) -> FontId {
    let face = match family {
        Some(family) => {
            let outcome = ctx.resolver.resolve(&FaceRequest {
                family: &family,
                bold,
                italic,
                declared: ctx.declared_fonts.kind_of(&family),
            });
            ctx.report.note_resolution(&family, &outcome);
            outcome.face
        }
        None => crate::docs::layout::fonts::face_id(bold, italic),
    };
    ctx.resolver.record_coverage(face, text, ctx.report);
    face
}

fn requested_family(properties: &RunProperties, scheme: Option<&FontScheme>) -> Option<String> {
    requested_font_family(properties, scheme)
}

fn declared_kind(family: Option<&str>, ctx: &FlowCtx<'_>) -> Option<GenericFamily> {
    ctx.declared_fonts.kind_of(family?)
}

fn alignment(properties: &ParagraphProperties) -> TextAlignment {
    match properties.alignment {
        Some(Alignment::Start) | None => TextAlignment::Start,
        Some(Alignment::End) => TextAlignment::End,
        Some(Alignment::Center) => TextAlignment::Center,
        Some(Alignment::Justify) => TextAlignment::Justify,
    }
}

fn break_control(properties: &ParagraphProperties) -> BreakControl {
    BreakControl {
        page_break_before: properties.page_break_before.unwrap_or(false),
        keep_next: properties.keep_next.unwrap_or(false),
        keep_lines: properties.keep_lines.unwrap_or(false),
        widow_control: properties.widow_control.unwrap_or(true),
    }
}

fn paragraph_break_control(
    properties: &ParagraphProperties,
    inlines: &[InlineNode],
) -> BreakControl {
    let mut break_control = break_control(properties);
    if !break_control.keep_next && carries_flow_relative_float(inlines) {
        break_control.keep_next = true;
    }
    break_control
}

fn carries_flow_relative_float(inlines: &[InlineNode]) -> bool {
    let flow_relative_overlay = |anchor: &DrawingAnchor| {
        matches!(anchor.wrap, WrapMode::None)
            && matches!(
                anchor.vertical.relative_from,
                VerticalAnchor::Paragraph | VerticalAnchor::Line
            )
    };
    inlines.iter().any(|inline| match inline {
        InlineNode::AnchoredDrawing(drawing) => flow_relative_overlay(&drawing.anchor),
        InlineNode::Group(group) => group.anchor.as_ref().is_some_and(flow_relative_overlay),
        InlineNode::EmbeddedObject(object) => {
            object.anchor.as_ref().is_some_and(flow_relative_overlay)
        }
        _ => false,
    })
}

fn box_metrics(properties: &ParagraphProperties) -> BoxMetrics {
    let spacing = properties.spacing.as_ref();
    let indent = properties.indentation.as_ref();
    let auto = auto_paragraph_space(properties);
    let before = match spacing {
        Some(s) if s.before_auto == Some(true) => auto,
        Some(s) => s.before_twips.map_or(Twip::ZERO, Twip),
        None => Twip::ZERO,
    };
    let after = match spacing {
        Some(s) if s.after_auto == Some(true) => auto,
        Some(s) => s.after_twips.map_or(Twip::ZERO, Twip),
        None => Twip::ZERO,
    };
    let (band_before, band_after) = paragraph_border_bands(properties);
    BoxMetrics {
        space_before: before + band_before,
        space_after: after + band_after,
        indent_start: indent.and_then(|i| i.start_twips).map_or(Twip::ZERO, Twip),
        indent_end: indent.and_then(|i| i.end_twips).map_or(Twip::ZERO, Twip),
    }
}

pub(crate) fn auto_paragraph_space(properties: &ParagraphProperties) -> Twip {
    let half_points = properties
        .mark_run
        .as_deref()
        .and_then(|r| r.size_half_points)
        .unwrap_or(22);
    Twip((half_points as i32 * 10).max(0))
}

fn prepare_list_marker(
    node: crate::docs::model::NodeId,
    props: &mut ParagraphProperties,
    width: Twip,
    ctx: &mut FlowCtx,
    shaper: &dyn LineShaper,
) -> (LineConstraints, Option<PreparedMarker>) {
    let Some(reference) = props.numbering else {
        return (
            line_constraints(
                props,
                width,
                ctx.line_spacing_reduction,
                active_line_grid_pitch(props, ctx),
            ),
            None,
        );
    };
    let Some(resolved) = ctx.numbering.resolve(ctx.definitions, &reference) else {
        return (
            line_constraints(
                props,
                width,
                ctx.line_spacing_reduction,
                active_line_grid_pitch(props, ctx),
            ),
            None,
        );
    };
    if let Some(level_indent) = resolved.level_indent {
        props.indentation = Some(merge_indent_over(level_indent, props.indentation));
    }
    let marker_tabs = {
        let mut tabs = props.tabs.clone();
        tabs.extend(resolved.level_tabs.iter().cloned());
        tabs
    };
    let mut constraints = line_constraints(
        props,
        width,
        ctx.line_spacing_reduction,
        active_line_grid_pitch(props, ctx),
    );
    let marker_x = constraints.first_line_indent;

    if let Some(picture) = resolved.picture_bullet.as_ref()
        && let Some(media) = ctx.media.get(&picture.media)
    {
        let marker_width = Twip(picture.width);
        let suffix_width = if resolved.suffix == LevelSuffix::Space {
            let effective = ctx.cascade.resolve_run_in_table(
                ctx.para_style,
                &resolved.run_properties.clone().unwrap_or_default(),
                ctx.table_style.as_ref(),
            );
            let space = build_styled_run(" ", &effective, ctx);
            let range = ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0));
            shaper
                .shape_paragraph(
                    &[space],
                    LineConstraints {
                        max_width: Twip(1 << 28),
                        ..LineConstraints::default()
                    },
                    range,
                )
                .lines
                .first()
                .map_or(Twip::ZERO, |line| {
                    line.runs
                        .iter()
                        .flat_map(|run| &run.glyphs)
                        .fold(Twip::ZERO, |width, glyph| width + glyph.advance)
                })
        } else {
            Twip::ZERO
        };
        constraints.first_line_indent = numbering::body_indent(
            resolved.suffix,
            marker_x,
            marker_width + suffix_width,
            constraints.indent_start,
            &marker_tabs,
            ctx.default_tab,
        );
        return (
            constraints,
            Some(PreparedMarker::picture(InlineImage {
                media: media.part_name.clone(),
                origin: Point::new(marker_x, Twip::ZERO),
                size: Size::new(marker_width, Twip(picture.height)),
                crop: None,
                opacity: None,
                transform: Default::default(),
            })),
        );
    }
    let level_rpr = resolved.run_properties.unwrap_or_default();
    let mut effective =
        ctx.cascade
            .resolve_run_in_table(ctx.para_style, &level_rpr, ctx.table_style.as_ref());
    let family = requested_family(&effective, ctx.scheme);
    let (glyph_text, remapped) = map_marker_glyphs(&resolved.text, family.as_deref());
    if remapped {
        effective.font_ref = None;
    }
    let marker_text = match resolved.suffix {
        LevelSuffix::Space => format!("{glyph_text} "),
        LevelSuffix::Tab | LevelSuffix::Nothing => glyph_text,
    };
    if marker_text.is_empty() {
        constraints.first_line_indent = numbering::body_indent(
            resolved.suffix,
            marker_x,
            Twip::ZERO,
            constraints.indent_start,
            &marker_tabs,
            ctx.default_tab,
        );
        return (constraints, None);
    }
    let mut marker_run = build_styled_run(&marker_text, &effective, ctx);
    if let Some(scale) = bullet_scale(&marker_text) {
        let scaled = (marker_run.size.raw() as f32 * scale).round() as i32;
        marker_run.size = Twip(scaled.max(1));
    }
    let range = ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0));
    let unwrapped = LineConstraints {
        max_width: Twip(1 << 28),
        ..LineConstraints::default()
    };
    let layout = shaper.shape_paragraph(std::slice::from_ref(&marker_run), unwrapped, range);
    let (runs, marker_width, ascent, descent) = match layout.lines.into_iter().next() {
        Some(line) => {
            let marker_width = line
                .runs
                .iter()
                .map(|r| r.origin.x + r.glyphs.iter().fold(Twip::ZERO, |a, g| a + g.advance))
                .max()
                .unwrap_or(Twip::ZERO);
            (line.runs, marker_width, line.ascent, line.descent)
        }
        None => (Vec::new(), Twip::ZERO, Twip::ZERO, Twip::ZERO),
    };
    constraints.first_line_indent = numbering::body_indent(
        resolved.suffix,
        marker_x,
        marker_width,
        constraints.indent_start,
        &marker_tabs,
        ctx.default_tab,
    );
    (
        constraints,
        Some(PreparedMarker::new(runs, marker_x, ascent, descent)),
    )
}

pub(crate) fn merge_indent_over(base: Indentation, over: Option<Indentation>) -> Indentation {
    let Some(over) = over else {
        return base;
    };
    Indentation {
        start_twips: over.start_twips.or(base.start_twips),
        end_twips: over.end_twips.or(base.end_twips),
        first_line_twips: over.first_line_twips.or(base.first_line_twips),
        hanging_twips: over.hanging_twips.or(base.hanging_twips),
    }
}

fn line_constraints(
    properties: &ParagraphProperties,
    width: Twip,
    line_spacing_reduction: u32,
    line_grid_pitch: Option<Twip>,
) -> LineConstraints {
    let spacing = properties.spacing.as_ref();
    let metrics = box_metrics(properties);
    let indent = properties.indentation.as_ref();
    let first_line_indent = match indent {
        Some(i) if i.hanging_twips.unwrap_or(0) != 0 => Twip(-i.hanging_twips.unwrap_or(0)),
        Some(i) => Twip(i.first_line_twips.unwrap_or(0)),
        None => Twip::ZERO,
    };
    let max_width =
        Twip((width.raw() - metrics.indent_start.raw() - metrics.indent_end.raw()).max(1));
    let (line_height_percent, line_at_least, line_exact) = match spacing {
        Some(s) => match s.line_rule {
            Some(LineRule::Exact) => (None, None, s.line_twips.map(Twip)),
            Some(LineRule::AtLeast) => (None, s.line_twips.map(Twip), None),
            Some(LineRule::Auto) | None => (
                s.line_percent.map(|p| {
                    let reduction =
                        ((line_spacing_reduction.saturating_add(500)) / 1_000).min(99) as u16;
                    p.saturating_sub(reduction).max(1)
                }),
                None,
                None,
            ),
        },
        None => (None, None, None),
    };
    LineConstraints {
        max_width,
        margin_width: width,
        indent_start: metrics.indent_start,
        rtl: properties.bidi.unwrap_or(false),
        alignment: alignment(properties),
        line_height_percent,
        line_at_least,
        line_exact,
        line_grid_pitch,
        first_line_indent,
    }
}

fn active_line_grid_pitch(properties: &ParagraphProperties, ctx: &FlowCtx<'_>) -> Option<Twip> {
    if properties.snap_to_grid == Some(false) {
        return None;
    }
    let grid = ctx.line_grid?;
    if ctx.table_depth > 0 && !grid.adjust_line_height_in_table {
        return None;
    }
    Some(grid.pitch)
}

fn section_break_forces_page(sections: &[SectionBoundary], ended: SectionId) -> bool {
    let Some(index) = sections.iter().position(|s| s.id == ended) else {
        return false;
    };
    let Some(next) = sections.get(index + 1) else {
        return false;
    };
    !matches!(
        next.section_type,
        Some(SectionType::Continuous | SectionType::NextColumn)
    )
}

fn apply_section_break(lines: &mut LineLayout, properties: &ParagraphProperties, ctx: &FlowCtx) {
    if let Some(ended) = properties.section_break
        && section_break_forces_page(ctx.sections, ended)
        && let Some(last) = lines.lines.last_mut()
    {
        last.line_break = LineBreak::Page;
        last.page_break_after = true;
    }
}

fn apply_section_break_to_fragment(
    fragment: &mut BlockFragment,
    properties: &ParagraphProperties,
    ctx: &FlowCtx,
) {
    if let BlockFragment::Paragraph { lines, .. } = fragment {
        apply_section_break(lines, properties, ctx);
    }
}

fn ensure_nonempty_paragraph(
    layout: &mut LineLayout,
    props: &ParagraphProperties,
    ctx: &mut FlowCtx,
    shaper: &dyn LineShaper,
    width: Twip,
    range: ModelRange,
) {
    if !layout.lines.is_empty() {
        return;
    }
    let mark = props.mark_run.as_deref().cloned().unwrap_or_default();
    let styled = styled_run(" ", &mark, ctx);
    let constraints = line_constraints(
        props,
        width,
        ctx.line_spacing_reduction,
        active_line_grid_pitch(props, ctx),
    );
    let probe = shaper.shape_paragraph(&[styled], constraints, range);
    if let Some(mut line) = probe.lines.into_iter().next() {
        let anchor = empty_line_origin(&constraints).and_then(|x| {
            line.runs
                .iter()
                .find(|run| !run.is_marker)
                .cloned()
                .map(|mut run| {
                    run.glyphs.clear();
                    run.origin.x = x;
                    run
                })
        });
        line.runs.clear();
        line.runs.extend(anchor);
        line.images.clear();
        line.fields.clear();
        line.text_boxes.clear();
        line.bars.clear();
        line.tab_extents.clear();
        line.range = range;
        line.line_break = LineBreak::ParagraphEnd;
        layout.lines.push(line);
    }
}

fn empty_line_origin(constraints: &LineConstraints) -> Option<Twip> {
    let width = constraints.max_width.raw().max(0);
    match (constraints.alignment, constraints.rtl) {
        (TextAlignment::Center, _) => Some(Twip(width / 2)),
        (TextAlignment::End, false) | (TextAlignment::Start | TextAlignment::Justify, true) => {
            Some(Twip(width))
        }
        _ => None,
    }
}

fn paragraph_decor(properties: &ParagraphProperties, width: Twip) -> ParagraphDecor {
    let shading = properties.shading.fill.map(|c| [c.r, c.g, c.b, 255]);
    let b = &properties.borders;
    let borders = BlockBorders {
        top: single_edge(b.top.as_ref()),
        bottom: single_edge(b.bottom.as_ref()),
        start: single_edge(b.start.as_ref()),
        end: single_edge(b.end.as_ref()),
    };
    if shading.is_none() && borders.is_empty() {
        return ParagraphDecor::default();
    }
    let space = BlockBorderSpace {
        top: edge_space(borders.top, b.top.as_ref()),
        bottom: edge_space(borders.bottom, b.bottom.as_ref()),
        start: edge_space(borders.start, b.start.as_ref()),
        end: edge_space(borders.end, b.end.as_ref()),
    };
    ParagraphDecor {
        shading,
        borders,
        space,
        width,
    }
}

fn edge_space(resolved: Option<ResolvedEdge>, authored: Option<&BorderEdge>) -> Twip {
    if resolved.is_none() {
        return Twip::ZERO;
    }
    Twip(authored.and_then(|e| e.space_points).unwrap_or(0) as i32 * 20)
}

fn paragraph_border_bands(properties: &ParagraphProperties) -> (Twip, Twip) {
    let b = &properties.borders;
    let band = |authored: Option<&BorderEdge>| {
        single_edge(authored).map_or(Twip::ZERO, |edge| {
            edge_space(Some(edge), authored) + edge.width
        })
    };
    (band(b.top.as_ref()), band(b.bottom.as_ref()))
}

fn single_edge(edge: Option<&BorderEdge>) -> Option<ResolvedEdge> {
    let edge = edge?;
    if !is_visible_border(edge) {
        return None;
    }
    let color = edge.color.map_or([0, 0, 0, 255], |c| [c.r, c.g, c.b, 255]);
    let width = edge
        .size_eighth_points
        .map_or(Twip(10), |sz| Twip(((sz * 20) / 8).max(1) as i32));
    Some(ResolvedEdge {
        color,
        width,
        pattern: border_pattern(&edge.style),
    })
}

pub(crate) fn highlight_rgba(color: HighlightColor) -> Option<[u8; 4]> {
    let (r, g, b) = match color {
        HighlightColor::None => return None,
        HighlightColor::Black => (0, 0, 0),
        HighlightColor::Blue => (0, 0, 255),
        HighlightColor::Cyan => (0, 255, 255),
        HighlightColor::DarkBlue => (0, 0, 139),
        HighlightColor::DarkCyan => (0, 139, 139),
        HighlightColor::DarkGray => (169, 169, 169),
        HighlightColor::DarkGreen => (0, 100, 0),
        HighlightColor::DarkMagenta => (139, 0, 139),
        HighlightColor::DarkRed => (139, 0, 0),
        HighlightColor::DarkYellow => (153, 153, 0),
        HighlightColor::Green => (0, 255, 0),
        HighlightColor::LightGray => (211, 211, 211),
        HighlightColor::Magenta => (255, 0, 255),
        HighlightColor::Red => (255, 0, 0),
        HighlightColor::White => (255, 255, 255),
        HighlightColor::Yellow => (255, 255, 0),
    };
    Some([r, g, b, 255])
}

pub(crate) fn shading_rgba(
    shading: &crate::docs::model::v1::Shading,
    palette: Option<&ResolvedPalette>,
) -> Option<[u8; 4]> {
    if let Some(color) = shading.fill {
        return Some([color.r, color.g, color.b, 255]);
    }
    let theme = shading.theme_fill?;
    let palette = palette?;
    Some(apply_tint_shade(
        palette.slot(theme.slot),
        theme.theme_tint.map(tint_shade_factor),
        theme.theme_shade.map(tint_shade_factor),
    ))
}

const ALT_CHUNK_PLACEHOLDER_TEXT: &str = "\u{2b1a} altChunk (embedded content not rendered)";

fn alt_chunk_fragment(
    chunk: &AltChunk,
    shaper: &dyn LineShaper,
    width: Twip,
    ctx: &mut FlowCtx,
) -> BlockFragment {
    ctx.para_style = None;
    let range = ModelRange::new(ModelPos::new(chunk.id, 0), ModelPos::new(chunk.id, 0));
    let run = styled_run(ALT_CHUNK_PLACEHOLDER_TEXT, &RunProperties::default(), ctx);
    let props = ParagraphProperties::default();
    let constraints = line_constraints(
        &props,
        width,
        ctx.line_spacing_reduction,
        active_line_grid_pitch(&props, ctx),
    );
    let lines = shaper.shape_paragraph(&[run], constraints, range);
    let decor = alt_chunk_decor(width);
    BlockFragment::Paragraph {
        id: chunk.id,
        lines,
        box_metrics: BoxMetrics {
            space_before: decor.band_before(),
            space_after: decor.band_after(),
            ..BoxMetrics::default()
        },
        break_control: BreakControl::default(),
        decor,
    }
}

fn alt_chunk_decor(width: Twip) -> ParagraphDecor {
    let edge = ResolvedEdge {
        color: [128, 128, 128, 255],
        width: Twip(10),
        pattern: BorderPattern::Dashed,
    };
    ParagraphDecor {
        shading: None,
        borders: BlockBorders {
            top: Some(edge),
            bottom: Some(edge),
            start: Some(edge),
            end: Some(edge),
        },
        space: BlockBorderSpace {
            top: Twip(40),
            bottom: Twip(40),
            start: Twip(40),
            end: Twip(40),
        },
        width,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::layout::shape::ParleyShaper;
    use crate::docs::model::v1::VerticalMerge;

    #[test]
    fn unset_widow_control_resolves_on_by_default() {
        let props = ParagraphProperties::default();
        assert_eq!(props.widow_control, None, "model leaves it unset");
        assert!(
            break_control(&props).widow_control,
            "an unset widow_control resolves to ON at the layout boundary"
        );
        let off = ParagraphProperties {
            widow_control: Some(false),
            ..ParagraphProperties::default()
        };
        assert!(!break_control(&off).widow_control);
    }
    use crate::docs::model::NodeId;
    use crate::docs::model::v1::{
        BlockNode, CommentId, Definitions, Document, EmbeddedObject, EmbeddedPart, Extent,
        InlineNode, Math, MathExpression, MediaId, MediaReference, NoBreakHyphen, Note, NoteId,
        NoteReference, Paragraph, ParagraphProperties, Run, RunProperties, SoftHyphen, Spacing,
    };

    fn run_node(id: u64, text: &str, properties: RunProperties) -> InlineNode {
        InlineNode::Run(Run {
            id: NodeId::from_parts(id, 1).unwrap(),
            properties: properties.into(),
            text: text.to_owned(),
        })
    }

    fn paragraph(id: u64, inlines: Vec<InlineNode>) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(id, 1).unwrap(),
            properties: ParagraphProperties::default().into(),
            inlines,
        })
    }

    fn document(body: Vec<BlockNode>) -> Document {
        Document::new(
            NodeId::from_parts(1, 1).unwrap(),
            body,
            Definitions::default(),
        )
        .unwrap()
    }

    fn document_with_definitions(body: Vec<BlockNode>, definitions: Definitions) -> Document {
        Document::new(NodeId::from_parts(1, 1).unwrap(), body, definitions).unwrap()
    }

    #[test]
    fn a_tight_window_of_the_galley_equals_the_same_slice_of_a_whole_build() {
        let contextual = |id: u64| {
            BlockNode::Paragraph(Paragraph {
                id: NodeId::from_parts(id, 1).unwrap(),
                properties: ParagraphProperties {
                    spacing: Some(Spacing {
                        before_twips: Some(240),
                        after_twips: Some(240),
                        ..Spacing::default()
                    }),
                    contextual_spacing: Some(true),
                    ..ParagraphProperties::default()
                }
                .into(),
                inlines: vec![run_node(
                    id + 5_000_000,
                    "a paragraph that collapses its spacing against its neighbours",
                    RunProperties::default(),
                )],
            })
        };
        let document = document((0..24).map(|i| contextual(100 + i)).collect());
        let shaper = ParleyShaper::new();
        let width = Twip::from_points(400);
        let whole = build_galley_for_blocks(&document, &shaper, document.body(), width);
        let block_starts: Vec<u32> = (0..whole.len() as u32).collect();

        let mut collapsed = 0;
        for (from, to) in [(0usize, 4usize), (0, 9), (0, 11), (0, 23), (0, 24)] {
            let (window, base) = flow_body_range(
                &document,
                &shaper,
                document.body(),
                width,
                0,
                from..to,
                &block_starts,
                NoteFlow::default(),
                None,
                &FoldSet::EMPTY,
                MeasureFit::Bleed,
                MeasureResume::default(),
            );
            assert_eq!(
                base as usize, from,
                "window {from}..{to} reported base {base}"
            );
            assert_eq!(
                window,
                whole[from..to].to_vec(),
                "window {from}..{to} differs from the same slice of a whole build"
            );
            if to < whole.len()
                && let Some(BlockFragment::Paragraph { box_metrics, .. }) = window.last()
                && box_metrics.space_after == Twip::ZERO
            {
                collapsed += 1;
            }
        }
        assert!(
            collapsed >= 3,
            "the windows must actually end on a collapsed edge, or the lookahead \
             they exist to test is never exercised ({collapsed})"
        );
    }

    #[test]
    fn a_stateless_document_flows_identically_from_any_block() {
        let plain = |id: u64| {
            paragraph(
                id,
                vec![run_node(
                    id + 5_000_000,
                    "a paragraph carrying no numbering, style, drop cap or contextual spacing",
                    RunProperties::default(),
                )],
            )
        };
        let document = document((0..24).map(|i| plain(200 + i)).collect());
        let shaper = ParleyShaper::new();
        let width = Twip::from_points(400);
        let whole = build_galley_for_blocks(&document, &shaper, document.body(), width);
        let block_starts: Vec<u32> = (0..whole.len() as u32).collect();

        for (from, to) in [(3usize, 7usize), (11, 12), (18, 24), (23, 24)] {
            let (window, base) = flow_body_range(
                &document,
                &shaper,
                document.body(),
                width,
                from,
                from..to,
                &block_starts,
                NoteFlow::default(),
                None,
                &FoldSet::EMPTY,
                MeasureFit::Bleed,
                MeasureResume::default(),
            );
            assert_eq!(base as usize, from);
            assert_eq!(
                window,
                whole[from..to].to_vec(),
                "resuming the flow at block {from} changed fragments {from}..{to}"
            );
        }
    }

    #[test]
    fn contextual_spacing_collapses_gap_between_same_style_paragraphs() {
        let shaper = ParleyShaper::new();
        let spaced = |id: u64, contextual: bool| {
            BlockNode::Paragraph(Paragraph {
                id: NodeId::from_parts(id, 1).unwrap(),
                properties: ParagraphProperties {
                    spacing: Some(Spacing {
                        before_twips: Some(200),
                        after_twips: Some(200),
                        ..Spacing::default()
                    }),
                    contextual_spacing: Some(contextual),
                    ..ParagraphProperties::default()
                }
                .into(),
                inlines: vec![run_node(id * 10, "x", RunProperties::default())],
            })
        };
        let metrics = |galley: &[BlockFragment], i: usize| {
            let BlockFragment::Paragraph { box_metrics, .. } = &galley[i] else {
                panic!("paragraph fragment expected at {i}");
            };
            (box_metrics.space_before, box_metrics.space_after)
        };

        let both = build_galley(
            &document(vec![spaced(2, true), spaced(3, true)]),
            &shaper,
            Twip::from_points(400),
        );
        assert_eq!(
            metrics(&both, 0).1,
            Twip::ZERO,
            "first space_after collapses"
        );
        assert_eq!(
            metrics(&both, 1).0,
            Twip::ZERO,
            "second space_before collapses"
        );
        assert_eq!(metrics(&both, 0).0, Twip(200));
        assert_eq!(metrics(&both, 1).1, Twip(200));

        let one = build_galley(
            &document(vec![spaced(2, false), spaced(3, true)]),
            &shaper,
            Twip::from_points(400),
        );
        assert_eq!(metrics(&one, 0).1, Twip(200), "unflagged first keeps after");
        assert_eq!(
            metrics(&one, 1).0,
            Twip::ZERO,
            "flagged second drops before"
        );

        let alone = build_galley(
            &document(vec![spaced(2, true)]),
            &shaper,
            Twip::from_points(400),
        );
        assert_eq!(metrics(&alone, 0), (Twip(200), Twip(200)));
    }

    fn collected_items<'a>(
        definitions: &'a Definitions,
        inlines: &'a [InlineNode],
    ) -> Vec<FlowItem<'a>> {
        collected_items_view(definitions, inlines, ReviewView::Editing)
    }

    fn collected_items_view<'a>(
        definitions: &'a Definitions,
        inlines: &'a [InlineNode],
        review_view: ReviewView,
    ) -> Vec<FlowItem<'a>> {
        let resolver = FontResolver::new();
        let shaper = ParleyShaper::new();
        let mut report = FontResolutionReport::new();
        let mut ctx = FlowCtx {
            fit: MeasureFit::Bleed,
            review_view,
            resolver: &resolver,
            scheme: definitions.font_scheme.as_ref(),
            declared_fonts: &DeclaredFamilies::default(),
            report: &mut report,
            default_tab: crate::docs::layout::tabs::DEFAULT_TAB_STOP,
            media: &definitions.media,
            palette: None,
            cascade: StyleCascade::new(definitions),
            para_style: None,
            table_style: None,
            sections: &[],
            definitions,
            numbering: NumberingState::new(),
            folds: &FoldSet::EMPTY,
            suppress_above_level: None,
            resume_snapshot: None,
            text_scale: 100_000,
            line_spacing_reduction: 0,
            line_grid: None,
            table_depth: 0,
            paragraph_float_exclusions: None,
            note_label: None,
            note_labels: None,
            chart_index: ChartIndex::default(),
        };
        let mut items = Vec::new();
        collect_items(
            inlines,
            &mut items,
            &shaper,
            Twip::from_points(400),
            &mut ctx,
        );
        items
    }

    fn run_texts(items: &[FlowItem<'_>]) -> Vec<String> {
        items
            .iter()
            .filter_map(|item| match item {
                FlowItem::Run(run) => Some(run.text.to_string()),
                _ => None,
            })
            .collect()
    }

    fn first_paragraph_lines(galley: &[BlockFragment]) -> &crate::docs::layout::text::LineLayout {
        match &galley[0] {
            BlockFragment::Paragraph { lines, .. } => lines,
            BlockFragment::TableRow { .. } => panic!("expected a paragraph fragment"),
        }
    }

    fn styled_runs_for(text: &str, properties: RunProperties) -> Vec<StyledRun<'static>> {
        let definitions = Definitions::default();
        let resolver = FontResolver::new();
        let mut report = FontResolutionReport::new();
        let mut ctx = FlowCtx {
            fit: MeasureFit::Bleed,
            review_view: ReviewView::Editing,
            resolver: &resolver,
            scheme: definitions.font_scheme.as_ref(),
            declared_fonts: &DeclaredFamilies::default(),
            report: &mut report,
            default_tab: crate::docs::layout::tabs::DEFAULT_TAB_STOP,
            media: &definitions.media,
            palette: None,
            cascade: StyleCascade::new(&definitions),
            para_style: None,
            table_style: None,
            sections: &[],
            definitions: &definitions,
            numbering: NumberingState::new(),
            folds: &FoldSet::EMPTY,
            suppress_above_level: None,
            resume_snapshot: None,
            text_scale: 100_000,
            line_spacing_reduction: 0,
            line_grid: None,
            table_depth: 0,
            paragraph_float_exclusions: None,
            note_label: None,
            note_labels: None,
            chart_index: ChartIndex::default(),
        };
        let mut out = Vec::new();
        push_styled_runs(text, &properties, &mut ctx, &mut out);
        out.into_iter()
            .map(|r| StyledRun {
                text: Cow::Owned(r.text.into_owned()),
                requested_family: r.requested_family.map(|f| Cow::Owned(f.into_owned())),
                requested_family_kind: r.requested_family_kind,
                ..r
            })
            .collect()
    }

    fn named_font_ref(name: &str) -> Option<crate::docs::model::v1::FontRef> {
        Some(crate::docs::model::v1::FontRef::Named(
            crate::docs::model::v1::FontName {
                name: name.to_owned(),
            },
        ))
    }

    #[test]
    fn line_constraints_derive_rtl_from_paragraph_bidi() {
        let width = Twip::from_points(400);

        let ltr = line_constraints(&ParagraphProperties::default(), width, 0, None);
        assert!(!ltr.rtl, "a paragraph without w:bidi is left-to-right");

        let rtl_props = ParagraphProperties {
            bidi: Some(true),
            ..ParagraphProperties::default()
        };
        let rtl = line_constraints(&rtl_props, width, 0, None);
        assert!(rtl.rtl, "a w:bidi paragraph is right-to-left");

        let off_props = ParagraphProperties {
            bidi: Some(false),
            ..ParagraphProperties::default()
        };
        let off = line_constraints(&off_props, width, 0, None);
        assert!(
            !off.rtl,
            "an explicit w:bidi=off paragraph is left-to-right"
        );
    }

    #[test]
    fn mixed_script_run_selects_the_east_asian_face_for_cjk_only() {
        let properties = RunProperties {
            font_ref: named_font_ref("Latin Font"),
            font_ref_east_asia: named_font_ref("EA Font"),
            ..RunProperties::default()
        };
        let runs = styled_runs_for("A中B", properties);

        assert_eq!(runs.len(), 3, "the run splits at each script boundary");
        assert_eq!(runs[0].text, "A");
        assert_eq!(
            runs[0].requested_family.as_deref(),
            Some("Latin Font"),
            "Latin code points keep the ascii/hAnsi face"
        );
        assert_eq!(runs[1].text, "中");
        assert_eq!(
            runs[1].requested_family.as_deref(),
            Some("EA Font"),
            "CJK code points use the eastAsia face"
        );
        assert_eq!(runs[2].text, "B");
        assert_eq!(
            runs[2].requested_family.as_deref(),
            Some("Latin Font"),
            "Latin code points after the CJK span keep the ascii/hAnsi face"
        );
    }

    #[test]
    fn complex_script_run_uses_the_cs_face_bold_and_size() {
        let properties = RunProperties {
            font_ref: named_font_ref("Latin Font"),
            font_ref_cs: named_font_ref("CS Font"),
            bold: Some(false),
            bold_complex: Some(true),
            size_half_points: Some(24),
            size_complex_half_points: Some(40),
            ..RunProperties::default()
        };
        let runs = styled_runs_for("العربية", properties);

        assert_eq!(runs.len(), 1, "an all-complex run is a single cs span");
        assert_eq!(
            runs[0].requested_family.as_deref(),
            Some("CS Font"),
            "complex code points use the cs face"
        );
        assert!(
            runs[0].bold,
            "complex code points use w:bCs (bold), not w:b"
        );
        assert_eq!(
            runs[0].size,
            Twip::from_points(20),
            "complex code points shape at w:szCs (20pt), not w:sz (12pt)"
        );
    }

    #[test]
    fn latin_run_without_per_script_fields_is_a_single_unchanged_run() {
        let properties = RunProperties {
            font_ref: named_font_ref("Latin Font"),
            size_half_points: Some(24),
            ..RunProperties::default()
        };
        let runs = styled_runs_for("Hello world 123", properties);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "Hello world 123");
        assert_eq!(runs[0].requested_family.as_deref(), Some("Latin Font"));
        assert_eq!(runs[0].size, Twip::from_points(12));
    }

    #[test]
    fn stacking_a_multiline_batch_applies_its_base_once() {
        use crate::docs::layout::model::{ModelPos, ModelRange};
        use crate::docs::layout::text::{Decoration, FontId, Glyph, GlyphRun, LineBreak};

        let node = NodeId::from_parts(99, 1).unwrap();
        let range = ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 1));
        let line = |baseline| Line {
            runs: vec![GlyphRun {
                is_marker: false,
                is_leader: false,
                node: None,
                font: FontId(0),
                size: Twip(100),
                ascent: Twip(0),
                descent: Twip(0),
                character_scale_percent: 100,
                color: [0, 0, 0, 255],
                origin: Point::new(Twip::ZERO, Twip(baseline)),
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
            }],
            ascent: Twip(80),
            descent: Twip(20),
            height: Twip(100),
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
        let mut out = Vec::new();
        let mut cursor = Twip(500);
        stack_lines(&mut out, vec![line(80), line(180)], &mut cursor);

        assert_eq!(out[0].runs[0].origin.y, Twip(580));
        assert_eq!(
            out[1].runs[0].origin.y,
            Twip(680),
            "the preceding line height must not be added a second time"
        );
        assert_eq!(cursor, Twip(700));
    }

    #[test]
    fn a_block_sdt_flows_its_children_at_nonzero_height() {
        use crate::docs::model::v1::{BlockSdt, SdtProperties};
        let sdt = BlockNode::Sdt(Box::new(BlockSdt {
            id: NodeId::from_parts(20, 1).unwrap(),
            properties: SdtProperties::default(),
            blocks: vec![
                paragraph(
                    21,
                    vec![run_node(22, "inside one", RunProperties::default())],
                ),
                paragraph(
                    23,
                    vec![run_node(24, "inside two", RunProperties::default())],
                ),
            ],
        }));
        let shaper = ParleyShaper::new();
        let galley = build_galley(&document(vec![sdt]), &shaper, Twip::from_points(400));
        assert_eq!(
            galley.len(),
            2,
            "the block SDT's two child paragraphs each flow to a fragment"
        );
        let ids: Vec<NodeId> = galley
            .iter()
            .map(|f| match f {
                BlockFragment::Paragraph { id, .. } => *id,
                BlockFragment::TableRow { .. } => panic!("expected paragraph fragments"),
            })
            .collect();
        assert_eq!(
            ids,
            vec![
                NodeId::from_parts(21, 1).unwrap(),
                NodeId::from_parts(23, 1).unwrap()
            ],
            "child NodeIds are preserved, not rewritten"
        );
        let total: i32 = galley.iter().map(|f| f.height().raw()).sum();
        assert!(total > 0, "the SDT's children occupy real vertical space");
    }

    #[test]
    fn a_hard_line_break_splits_a_paragraph_into_two_lines() {
        use crate::docs::model::v1::{Break, BreakKind};
        let para = paragraph(
            10,
            vec![
                run_node(11, "before", RunProperties::default()),
                InlineNode::Break(Break {
                    id: NodeId::from_parts(12, 1).unwrap(),
                    kind: BreakKind::Line,
                }),
                run_node(13, "after", RunProperties::default()),
            ],
        );
        let shaper = ParleyShaper::new();
        let galley = build_galley(&document(vec![para]), &shaper, Twip::from_points(400));
        let lines = first_paragraph_lines(&galley);
        assert_eq!(lines.lines.len(), 2, "the hard break yields two lines");
        assert!(
            !lines.lines[0].page_break_after,
            "a line break is not a page break"
        );
    }

    #[test]
    fn field_range_markers_are_inert_and_their_result_flows_as_paragraphs() {
        use crate::docs::model::v1::{
            FieldKind, FieldRange, FieldRangeEnd, FieldRangeId, FieldRangeStart,
        };
        let field = FieldRangeId::new(NodeId::from_parts(90, 1).unwrap());
        let mut definitions = Definitions::default();
        definitions.field_ranges.insert(
            field,
            FieldRange {
                instruction: " TOC \\o \"1-3\" \\h \\z \\u ".to_owned(),
                kind: FieldKind::Toc,
                update: Default::default(),
            },
        );
        let start = InlineNode::FieldRangeStart(FieldRangeStart {
            id: NodeId::from_parts(91, 1).unwrap(),
            field,
        });
        let end = InlineNode::FieldRangeEnd(FieldRangeEnd {
            id: NodeId::from_parts(92, 1).unwrap(),
            field,
        });

        let entries = || {
            vec![
                paragraph(
                    20,
                    vec![run_node(21, "First chapter", RunProperties::default())],
                ),
                paragraph(
                    30,
                    vec![run_node(31, "Second chapter", RunProperties::default())],
                ),
            ]
        };
        let mut with_markers = vec![paragraph(10, vec![start])];
        with_markers.extend(entries());
        with_markers.push(paragraph(40, vec![end]));

        let mut without_markers = vec![paragraph(10, Vec::new())];
        without_markers.extend(entries());
        without_markers.push(paragraph(40, Vec::new()));

        let shaper = ParleyShaper::new();
        let width = Twip::from_points(400);
        let ranged = build_galley(
            &document_with_definitions(with_markers, definitions),
            &shaper,
            width,
        );
        let plain = build_galley(&document(without_markers), &shaper, width);
        assert_eq!(
            ranged, plain,
            "the markers change nothing about the flowed galley: they are zero-width \
             inert leaves and the field's result is ordinary paragraphs"
        );
        assert_eq!(
            ranged.len(),
            4,
            "one fragment per paragraph: the opener, two entries, the closer"
        );
        let BlockFragment::Paragraph { lines, .. } = &ranged[1] else {
            panic!("the first entry is a paragraph fragment: {:?}", ranged[1]);
        };
        assert_eq!(lines.lines.len(), 1);
        assert!(
            !lines.lines[0].runs.is_empty(),
            "the entry paragraph shaped its own text"
        );
    }

    #[test]
    fn a_page_break_threads_a_marker_to_the_paginator() {
        use crate::docs::model::v1::{Break, BreakKind};
        let para = paragraph(
            10,
            vec![
                run_node(11, "before", RunProperties::default()),
                InlineNode::Break(Break {
                    id: NodeId::from_parts(12, 1).unwrap(),
                    kind: BreakKind::Page,
                }),
                run_node(13, "after", RunProperties::default()),
            ],
        );
        let shaper = ParleyShaper::new();
        let galley = build_galley(&document(vec![para]), &shaper, Twip::from_points(400));
        let lines = first_paragraph_lines(&galley);
        assert_eq!(lines.lines.len(), 2);
        assert!(
            lines.lines[0].page_break_after,
            "the page break sets the paginator marker on the first line"
        );
    }

    #[test]
    fn a_tab_advances_to_the_paragraphs_tab_stop() {
        use crate::docs::model::v1::{Tab, TabAlignment, TabStop};
        let properties = ParagraphProperties {
            tabs: vec![TabStop {
                position_twips: 3000,
                alignment: TabAlignment::Start,
                leader: None,
            }],
            ..ParagraphProperties::default()
        };
        let para = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(10, 1).unwrap(),
            properties: properties.into(),
            inlines: vec![
                run_node(11, "A", RunProperties::default()),
                InlineNode::Tab(Tab {
                    id: NodeId::from_parts(12, 1).unwrap(),
                }),
                run_node(13, "B", RunProperties::default()),
            ],
        });
        let shaper = ParleyShaper::new();
        let galley = build_galley(&document(vec![para]), &shaper, Twip::from_points(400));
        let lines = first_paragraph_lines(&galley);
        assert_eq!(lines.lines.len(), 1);
        let b = lines.lines[0].runs.last().unwrap();
        assert!(
            (b.origin.x.raw() - 3000).abs() <= 20,
            "the tabbed run advances to the stop (3000), got {}",
            b.origin.x.raw()
        );
    }

    #[test]
    fn a_table_flows_to_a_row_fragment_with_positioned_cells() {
        use crate::docs::model::v1::{
            GridColumn, Table, TableCell, TableCellProperties, TableProperties, TableRow,
            TableRowProperties,
        };
        let cell = |id: u64, text: &str| TableCell {
            id: NodeId::from_parts(id, 1).unwrap(),
            properties: TableCellProperties::default(),
            blocks: vec![paragraph(
                id + 100,
                vec![run_node(id + 200, text, RunProperties::default())],
            )],
        };
        let table = BlockNode::Table(Box::new(Table {
            id: NodeId::from_parts(50, 1).unwrap(),
            grid: vec![
                GridColumn {
                    width_twips: Some(3000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![TableRow {
                id: NodeId::from_parts(51, 1).unwrap(),
                properties: TableRowProperties::default(),
                cells: vec![cell(60, "left cell"), cell(61, "right cell")],
            }],
        }));
        let shaper = ParleyShaper::new();
        let galley = build_galley(&document(vec![table]), &shaper, Twip::from_points(400));
        assert_eq!(galley.len(), 1, "the table flows to one row fragment");
        let BlockFragment::TableRow { cells, .. } = &galley[0] else {
            panic!("expected a table row");
        };
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].x, Twip::ZERO);
        assert_eq!(cells[0].width, Twip(3000));
        assert_eq!(cells[1].x, Twip(3000));
        assert!(!cells[0].blocks.is_empty() && !cells[1].blocks.is_empty());
    }

    #[test]
    fn cells_beyond_the_declared_grid_still_get_real_columns() {
        use crate::docs::model::v1::{
            GridColumn, Table, TableCell, TableCellProperties, TableProperties, TableRow,
            TableRowProperties,
        };
        let cell = |id: u64, text: &str| TableCell {
            id: NodeId::from_parts(id, 1).unwrap(),
            properties: TableCellProperties::default(),
            blocks: vec![paragraph(
                id + 100,
                vec![run_node(id + 200, text, RunProperties::default())],
            )],
        };
        let table = BlockNode::Table(Box::new(Table {
            id: NodeId::from_parts(50, 1).unwrap(),
            grid: vec![GridColumn {
                width_twips: Some(3000),
            }],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![TableRow {
                id: NodeId::from_parts(51, 1).unwrap(),
                properties: TableRowProperties::default(),
                cells: vec![cell(60, "one"), cell(61, "two"), cell(62, "three")],
            }],
        }));
        let shaper = ParleyShaper::new();
        let galley = build_galley(&document(vec![table]), &shaper, Twip::from_points(400));
        let BlockFragment::TableRow { cells, .. } = &galley[0] else {
            panic!("expected a table row");
        };
        assert_eq!(cells.len(), 3, "every cell is laid out");
        for (index, cell) in cells.iter().enumerate() {
            assert!(
                cell.width > Twip(1),
                "cell {index} is a {:?}-wide sliver; out-of-grid cells must get real columns",
                cell.width
            );
        }
    }

    #[test]
    fn a_runs_emphasis_mark_and_border_reach_its_decoration() {
        use crate::docs::model::v1::BorderEdge;

        let plain = run_decoration(&RunProperties::default(), None);
        assert_eq!(plain.emphasis, None, "an unmarked run carries no mark");
        assert_eq!(plain.border, None, "an unbordered run carries no box");

        let marked = run_decoration(
            &RunProperties {
                emphasis: Some(EmphasisMark::Comma),
                ..RunProperties::default()
            },
            None,
        );
        assert_eq!(marked.emphasis, Some(EmphasisMark::Comma));

        let cleared = run_decoration(
            &RunProperties {
                emphasis: Some(EmphasisMark::None),
                ..RunProperties::default()
            },
            None,
        );
        assert_eq!(cleared.emphasis, None, "`w:em=\"none\"` clears the mark");

        let bordered = run_decoration(
            &RunProperties {
                border: Some(BorderEdge {
                    style: "single".to_owned(),
                    size_eighth_points: Some(8),
                    color: Some(crate::docs::model::v1::RgbColor { r: 1, g: 2, b: 3 }),
                    space_points: None,
                    theme_color: None,
                }),
                ..RunProperties::default()
            },
            None,
        );
        let edge = bordered.border.expect("a single-style `w:bdr` is drawable");
        assert_eq!(edge.width, Twip(20), "8 eighth-points = 1pt = 20 twips");
        assert_eq!(edge.color, [1, 2, 3, 255]);

        let suppressed = run_decoration(
            &RunProperties {
                border: Some(BorderEdge {
                    style: "nil".to_owned(),
                    size_eighth_points: Some(8),
                    color: None,
                    space_points: None,
                    theme_color: None,
                }),
                ..RunProperties::default()
            },
            None,
        );
        assert_eq!(
            suppressed.border, None,
            "a `nil` edge is suppressed, not drawn as a hairline"
        );
    }

    #[test]
    fn the_galley_hash_sees_every_decoration_field() {
        use crate::docs::layout::text::Decoration;
        use crate::docs::model::v1::UnderlineStyle;
        use std::collections::hash_map::DefaultHasher;
        use std::hash::Hasher as _;

        let key = |d: &Decoration| {
            let mut hasher = DefaultHasher::new();
            hash_decoration(d, &mut hasher);
            hasher.finish()
        };

        let base = Decoration {
            underline: true,
            strikethrough: true,
            ..Decoration::default()
        };

        for (field, variant) in [
            (
                "underline_style",
                Decoration {
                    underline_style: UnderlineStyle::Double,
                    ..base
                },
            ),
            (
                "underline_color",
                Decoration {
                    underline_color: Some([255, 0, 0, 255]),
                    ..base
                },
            ),
            (
                "double_strike",
                Decoration {
                    double_strike: true,
                    ..base
                },
            ),
            (
                "underline",
                Decoration {
                    underline: false,
                    ..base
                },
            ),
            (
                "strikethrough",
                Decoration {
                    strikethrough: false,
                    ..base
                },
            ),
            (
                "emphasis",
                Decoration {
                    emphasis: Some(EmphasisMark::Dot),
                    ..base
                },
            ),
            (
                "border",
                Decoration {
                    border: Some(ResolvedEdge {
                        color: [0, 0, 0, 255],
                        width: Twip(20),
                        pattern: BorderPattern::Solid,
                    }),
                    ..base
                },
            ),
        ] {
            assert_ne!(
                key(&base),
                key(&variant),
                "changing {field} must change the cache key, or the page keeps \
                 painting the old decoration"
            );
        }
    }

    #[test]
    fn a_documents_column_count_is_capped() {
        use crate::docs::model::v1::{
            GridColumn, Table, TableCell, TableCellProperties, TableProperties, TableRow,
            TableRowProperties,
        };
        let spanning = |id: u64, span: u32| TableCell {
            id: NodeId::from_parts(id, 1).unwrap(),
            properties: TableCellProperties {
                grid_span: Some(span),
                ..TableCellProperties::default()
            },
            blocks: Vec::new(),
        };
        let table_of = |grid: Vec<GridColumn>, cells: Vec<TableCell>| Table {
            id: NodeId::from_parts(50, 1).unwrap(),
            grid,
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![TableRow {
                id: NodeId::from_parts(51, 1).unwrap(),
                properties: TableRowProperties::default(),
                cells,
            }],
        };

        let hostile = table_of(
            Vec::new(),
            (0..40).map(|i| spanning(60 + i, 100_000_000)).collect(),
        );
        assert_eq!(
            table_column_count(&hostile),
            MAX_TABLE_COLUMNS,
            "a document cannot choose the allocation size"
        );

        let ragged = table_of(
            vec![GridColumn {
                width_twips: Some(3000),
            }],
            vec![spanning(60, 1), spanning(61, 1), spanning(62, 1)],
        );
        assert_eq!(
            table_column_count(&ragged),
            3,
            "the grid widens to the cells"
        );

        let ordinary = table_of(
            vec![
                GridColumn {
                    width_twips: Some(3000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            vec![spanning(60, 1), spanning(61, 1)],
        );
        assert_eq!(
            table_column_count(&ordinary),
            2,
            "authored tables are unchanged"
        );

        assert_eq!(table_column_count(&table_of(Vec::new(), Vec::new())), 1);
    }

    #[test]
    fn wrap_carry_recognizes_a_left_margin_offset_float() {
        use crate::docs::model::v1::{
            AnchorHorizontal, AnchorVertical, DrawingAnchor, Extent, HorizontalAlign,
            HorizontalAnchor, HorizontalPosition, VerticalAnchor, VerticalPosition, WrapDistances,
            WrapMode,
        };

        let anchor = |position| DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Margin,
                position,
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Paragraph,
                position: VerticalPosition::Offset(0),
            },
            wrap: WrapMode::Square,
            wrap_text: None,
            wrap_distances: WrapDistances::default(),
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        };
        let extent = Extent {
            width_emu: 2000 * 635,
            height_emu: 800 * 635,
        };
        let content_width = Twip(9000);
        let wrap_carry = |anchor: &DrawingAnchor, extent: Extent, width: Twip| {
            let mut carries = wrap_carries(anchor, extent, width);
            assert!(carries.len() <= 1, "a box carries one exclusion");
            carries.pop()
        };

        let offset = wrap_carry(
            &anchor(HorizontalPosition::Offset(-7)),
            extent,
            content_width,
        )
        .expect("a left-margin offset float is a left wrap");
        assert_eq!(offset.side, InlineFloatSide::Left);
        assert_eq!(
            offset.width,
            Twip(2000),
            "a sub-twip posOffset rounds to the margin, so the object's own width is excluded"
        );
        assert_eq!(offset.height, Twip(800), "clearance is the object height");

        let aligned = wrap_carry(
            &anchor(HorizontalPosition::Align(HorizontalAlign::Left)),
            extent,
            content_width,
        )
        .expect("an align-left float is a left wrap");
        assert_eq!(aligned.side, InlineFloatSide::Left);

        let right = wrap_carry(
            &anchor(HorizontalPosition::Offset(3_000_000)),
            extent,
            content_width,
        )
        .expect("a right-positioned offset float is a right wrap");
        assert_eq!(right.side, InlineFloatSide::Right);
        assert_eq!(
            right.width,
            Twip(9000 - 4724),
            "the exclusion starts at the float, not at the paragraph edge"
        );
    }

    #[test]
    fn a_wrap_square_float_pushes_the_next_cell_paragraph_to_its_right() {
        use crate::docs::model::v1::{
            AnchorHorizontal, AnchorVertical, AnchoredDrawing, DrawingAnchor, Extent,
            HorizontalAnchor, HorizontalPosition, MediaId, Table, TableCell, TableCellProperties,
            TableProperties, TableRow, TableRowProperties, VerticalAnchor, VerticalPosition,
            WrapDistances, WrapMode,
        };
        use crate::docs::model::v1::{Definitions, GridColumn, MediaReference};

        let media = MediaId::new(NodeId::from_parts(71, 1).unwrap());

        let logo_width = Twip(2000);
        let float = InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
            hyperlink: None,
            opacity: None,
            id: NodeId::from_parts(70, 1).unwrap(),
            media,
            extent: Extent {
                width_emu: i64::from(logo_width.raw()) * 635,
                height_emu: 900 * 635,
            },
            anchor: DrawingAnchor {
                horizontal: AnchorHorizontal {
                    relative_from: HorizontalAnchor::Margin,
                    position: HorizontalPosition::Offset(-7),
                },
                vertical: AnchorVertical {
                    relative_from: VerticalAnchor::Paragraph,
                    position: VerticalPosition::Offset(0),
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
        let build = |include_float: bool| {
            let logo_inlines = if include_float {
                vec![float.clone()]
            } else {
                Vec::new()
            };
            let cell = TableCell {
                id: NodeId::from_parts(60, 1).unwrap(),
                properties: TableCellProperties::default(),
                blocks: vec![
                    paragraph(61, logo_inlines),
                    paragraph(63, vec![run_node(64, "tagline", RunProperties::default())]),
                ],
            };
            let table = BlockNode::Table(Box::new(Table {
                id: NodeId::from_parts(50, 1).unwrap(),
                grid: vec![GridColumn {
                    width_twips: Some(6000),
                }],
                grid_change: None,
                properties: TableProperties::default(),
                rows: vec![TableRow {
                    id: NodeId::from_parts(51, 1).unwrap(),
                    properties: TableRowProperties::default(),
                    cells: vec![cell],
                }],
            }));
            let mut definitions = Definitions::default();
            definitions.media.insert(
                media,
                MediaReference {
                    relationship_id: "rIdLogo".to_owned(),
                    media_type: "image/png".to_owned(),
                    part_name: "word/media/logo.png".to_owned(),
                },
            );
            let shaper = ParleyShaper::new();
            let galley = build_galley(
                &document_with_definitions(vec![table], definitions),
                &shaper,
                Twip::from_points(400),
            );
            let BlockFragment::TableRow { cells, .. } = &galley[0] else {
                panic!("expected a table row");
            };
            let BlockFragment::Paragraph { lines, .. } = &cells[0].blocks[1] else {
                panic!("expected the tagline paragraph fragment");
            };
            lines.lines[0].runs[0].origin.x
        };

        let without = build(false);
        let with = build(true);
        assert!(
            without.raw() < 200,
            "with no float the tagline starts at the cell's left edge (got {})",
            without.raw()
        );
        assert!(
            with.raw() >= logo_width.raw() - 50,
            "the wrapSquare float pushes the following tagline to its right \
             (expected >= ~{}, got {})",
            logo_width.raw(),
            with.raw()
        );
    }

    #[test]
    fn a_wrap_square_float_leaves_its_tagline_beside_it_not_below() {
        use crate::docs::model::v1::{
            AnchorHorizontal, AnchorVertical, AnchoredDrawing, Definitions, DrawingAnchor, Extent,
            GridColumn, HorizontalAnchor, HorizontalPosition, MediaId, MediaReference, Tab, Table,
            TableCell, TableCellProperties, TableProperties, TableRow, TableRowProperties,
            VerticalAnchor, VerticalPosition, WrapDistances, WrapMode,
        };

        let logo_height = Twip(1400);
        let logo_width = Twip(2000);
        let media = MediaId::new(NodeId::from_parts(71, 1).unwrap());
        let float = InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
            hyperlink: None,
            opacity: None,
            id: NodeId::from_parts(70, 1).unwrap(),
            media,
            extent: Extent {
                width_emu: i64::from(logo_width.raw()) * 635,
                height_emu: i64::from(logo_height.raw()) * 635,
            },
            anchor: DrawingAnchor {
                horizontal: AnchorHorizontal {
                    relative_from: HorizontalAnchor::Margin,
                    position: HorizontalPosition::Offset(-7),
                },
                vertical: AnchorVertical {
                    relative_from: VerticalAnchor::Paragraph,
                    position: VerticalPosition::Offset(0),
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
        let tagline = paragraph(
            63,
            vec![
                InlineNode::Tab(Tab {
                    id: NodeId::from_parts(64, 1).unwrap(),
                }),
                run_node(65, "tagline", RunProperties::default()),
            ],
        );
        let cell = TableCell {
            id: NodeId::from_parts(60, 1).unwrap(),
            properties: TableCellProperties::default(),
            blocks: vec![paragraph(61, vec![float]), tagline],
        };
        let table = BlockNode::Table(Box::new(Table {
            id: NodeId::from_parts(50, 1).unwrap(),
            grid: vec![GridColumn {
                width_twips: Some(6000),
            }],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![TableRow {
                id: NodeId::from_parts(51, 1).unwrap(),
                properties: TableRowProperties::default(),
                cells: vec![cell],
            }],
        }));
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rIdLogo".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/logo.png".to_owned(),
            },
        );
        let shaper = ParleyShaper::new();
        let galley = build_galley(
            &document_with_definitions(vec![table], definitions),
            &shaper,
            Twip::from_points(400),
        );

        let BlockFragment::TableRow { cells, height, .. } = &galley[0] else {
            panic!("expected a table row");
        };
        let BlockFragment::Paragraph { lines, .. } = &cells[0].blocks[1] else {
            panic!("expected the tagline paragraph fragment");
        };

        let tagline_height = cells[0].blocks[1].height();
        assert!(
            tagline_height.raw() < logo_height.raw() / 2,
            "the wrapSquare float must not reserve in-flow height in the tagline \
             paragraph (height {} should be one line, well under the float {})",
            tagline_height.raw(),
            logo_height.raw(),
        );
        let first = &lines.lines[0];
        assert!(
            !first.runs.is_empty() && !first.runs[0].glyphs.is_empty(),
            "the tagline text shaped onto the paragraph's first line"
        );
        assert!(
            first.runs[0].origin.y.raw() < 400,
            "the tagline glyphs sit at the paragraph top beside the logo, not \
             dropped below a barrier (got y={})",
            first.runs[0].origin.y.raw(),
        );

        assert!(
            first.runs[0].origin.x.raw() >= logo_width.raw() - 50,
            "the tagline starts to the right of the logo (got x={})",
            first.runs[0].origin.x.raw(),
        );

        assert!(
            height.raw() >= logo_height.raw() - 50,
            "the row grows to contain the anchored logo (row height {} >= float {})",
            height.raw(),
            logo_height.raw(),
        );
    }

    #[test]
    fn builds_a_shaped_fragment_per_paragraph() {
        let doc = document(vec![
            paragraph(
                10,
                vec![run_node(11, "First paragraph.", RunProperties::default())],
            ),
            paragraph(
                20,
                vec![run_node(
                    21,
                    "Second one, a bit longer.",
                    RunProperties::default(),
                )],
            ),
        ]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        assert_eq!(galley.len(), 2, "one fragment per paragraph");
        for fragment in &galley {
            let BlockFragment::Paragraph { lines, .. } = fragment else {
                panic!("expected a paragraph fragment");
            };
            assert!(!lines.lines.is_empty(), "the paragraph shaped to lines");
            assert!(fragment.height().raw() > 0, "positive height");
        }
    }

    #[test]
    fn run_size_and_color_flow_into_the_shaped_run() {
        use crate::docs::model::v1::{Color, RgbColor};
        let props = RunProperties {
            size_half_points: Some(48),
            color: Some(Color::Rgb(RgbColor {
                r: 200,
                g: 60,
                b: 20,
            })),
            ..RunProperties::default()
        };
        let doc = document(vec![paragraph(10, vec![run_node(11, "Big red", props)])]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!();
        };
        let run = &lines.lines[0].runs[0];
        assert_eq!(run.color, [200, 60, 20, 255], "run color flows to layout");
        assert!(
            run.size.raw() >= Twip::from_points(20).raw(),
            "24pt size flows through"
        );
    }

    #[test]
    fn dense_inline_runs_do_not_overprint() {
        use crate::docs::model::v1::{Color, HighlightColor, RgbColor, VerticalAlignment};
        let colored = |r, g, b| Some(Color::Rgb(RgbColor { r, g, b }));
        let inlines = vec![
            run_node(11, "Here is ", RunProperties::default()),
            run_node(
                12,
                "red",
                RunProperties {
                    color: colored(200, 0, 0),
                    ..RunProperties::default()
                },
            ),
            run_node(
                13,
                " strike",
                RunProperties {
                    strike: Some(true),
                    ..RunProperties::default()
                },
            ),
            run_node(
                14,
                "sup",
                RunProperties {
                    vertical_alignment: Some(VerticalAlignment::Superscript),
                    ..RunProperties::default()
                },
            ),
            run_node(
                15,
                "highlight",
                RunProperties {
                    highlight: Some(HighlightColor::Yellow),
                    ..RunProperties::default()
                },
            ),
            run_node(
                16,
                "INVERSE",
                RunProperties {
                    color: colored(255, 255, 255),
                    ..RunProperties::default()
                },
            ),
            run_node(17, " tail", RunProperties::default()),
        ];
        let doc = document(vec![paragraph(10, inlines)]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(600));
        let lines = first_paragraph_lines(&galley);
        assert_eq!(lines.lines.len(), 1, "the text fits on one line");
        let runs = &lines.lines[0].runs;
        assert!(
            runs.len() >= 6,
            "the brush/decoration changes split the line into distinct runs (got {})",
            runs.len()
        );

        let mut seen: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        for run in runs {
            for glyph in &run.glyphs {
                assert!(
                    seen.insert(glyph.cluster),
                    "cluster byte {} is emitted by two runs — runs overprint",
                    glyph.cluster
                );
            }
        }

        let mut prev_end = i32::MIN;
        for run in runs {
            let start = run.origin.x.raw();
            let end = start + run_advance(run).raw();
            assert!(
                start + 1 >= prev_end,
                "run at x={start} overprints the previous run ending at x={prev_end}"
            );
            prev_end = end;
        }
    }

    #[test]
    fn consecutive_paragraphs_have_positive_distinct_heights() {
        let doc = document(vec![
            paragraph(
                10,
                vec![run_node(11, "First paragraph", RunProperties::default())],
            ),
            paragraph(
                20,
                vec![run_node(21, "Second paragraph", RunProperties::default())],
            ),
        ]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let heights: Vec<i32> = galley
            .iter()
            .filter_map(|f| match f {
                BlockFragment::Paragraph { lines, .. } => Some(lines.height().raw()),
                BlockFragment::TableRow { .. } => None,
            })
            .collect();
        assert_eq!(heights.len(), 2, "two paragraph fragments");
        assert!(
            heights.iter().all(|&h| h > 0),
            "each paragraph has positive height so the next stacks below it: {heights:?}"
        );
    }

    fn sized_run(id: u64, text: &str, half_points: u32, properties: RunProperties) -> InlineNode {
        run_node(
            id,
            text,
            RunProperties {
                size_half_points: Some(half_points),
                ..properties
            },
        )
    }

    #[test]
    fn superscript_raises_and_shrinks_the_run() {
        use crate::docs::model::v1::VerticalAlignment;
        let base = sized_run(11, "x", 24, RunProperties::default());
        let sup = sized_run(
            12,
            "2",
            24,
            RunProperties {
                vertical_alignment: Some(VerticalAlignment::Superscript),
                ..RunProperties::default()
            },
        );
        let doc = document(vec![paragraph(10, vec![base, sup])]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let runs = &first_paragraph_lines(&galley).lines[0].runs;
        assert!(runs.len() >= 2, "base + superscript are distinct runs");
        let big = runs.iter().max_by_key(|r| r.size.raw()).unwrap();
        let small = runs.iter().min_by_key(|r| r.size.raw()).unwrap();
        assert!(
            small.size.raw() < big.size.raw(),
            "superscript shapes smaller ({} < {})",
            small.size.raw(),
            big.size.raw()
        );
        assert!(
            small.origin.y.raw() < big.origin.y.raw(),
            "superscript is raised above the baseline ({} < {})",
            small.origin.y.raw(),
            big.origin.y.raw()
        );
    }

    #[test]
    fn subscript_lowers_the_run() {
        use crate::docs::model::v1::VerticalAlignment;
        let base = sized_run(11, "x", 24, RunProperties::default());
        let sub = sized_run(
            12,
            "2",
            24,
            RunProperties {
                vertical_alignment: Some(VerticalAlignment::Subscript),
                ..RunProperties::default()
            },
        );
        let doc = document(vec![paragraph(10, vec![base, sub])]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let runs = &first_paragraph_lines(&galley).lines[0].runs;
        let big = runs.iter().max_by_key(|r| r.size.raw()).unwrap();
        let small = runs.iter().min_by_key(|r| r.size.raw()).unwrap();
        assert!(
            small.size.raw() < big.size.raw(),
            "subscript shapes smaller"
        );
        assert!(
            small.origin.y.raw() > big.origin.y.raw(),
            "subscript is lowered below the baseline ({} > {})",
            small.origin.y.raw(),
            big.origin.y.raw()
        );
    }

    #[test]
    fn position_raises_the_baseline_without_resizing() {
        let base = sized_run(11, "x", 24, RunProperties::default());
        let raised = sized_run(
            12,
            "y",
            24,
            RunProperties {
                position_half_points: Some(6),
                ..RunProperties::default()
            },
        );
        let doc = document(vec![paragraph(10, vec![base, raised])]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let runs = &first_paragraph_lines(&galley).lines[0].runs;
        assert!(runs.len() >= 2, "base + positioned are distinct runs");
        assert!(
            runs.iter().all(|r| r.size == runs[0].size),
            "w:position must not resize the run"
        );
        let min_y = runs.iter().map(|r| r.origin.y.raw()).min().unwrap();
        let max_y = runs.iter().map(|r| r.origin.y.raw()).max().unwrap();
        assert!(
            min_y < max_y,
            "the positioned run is raised above the baseline"
        );
    }

    fn glyph_ids(galley: &[BlockFragment]) -> Vec<u32> {
        first_paragraph_lines(galley)
            .lines
            .iter()
            .flat_map(|l| &l.runs)
            .flat_map(|r| &r.glyphs)
            .map(|g| g.id)
            .collect()
    }

    #[test]
    fn all_caps_shapes_like_pre_uppercased_text() {
        let shaper = ParleyShaper::new();
        let caps = document(vec![paragraph(
            10,
            vec![run_node(
                11,
                "abc",
                RunProperties {
                    all_caps: Some(true),
                    ..RunProperties::default()
                },
            )],
        )]);
        let plain = document(vec![paragraph(
            20,
            vec![run_node(21, "ABC", RunProperties::default())],
        )]);
        let caps_glyphs = glyph_ids(&build_galley(&caps, &shaper, Twip::from_points(400)));
        let plain_glyphs = glyph_ids(&build_galley(&plain, &shaper, Twip::from_points(400)));
        assert!(!caps_glyphs.is_empty(), "the all-caps run shaped to glyphs");
        assert_eq!(
            caps_glyphs, plain_glyphs,
            "all-caps `abc` shapes to the same glyphs as literal `ABC`"
        );
    }

    #[test]
    fn small_caps_splits_lowercase_at_three_quarter_size() {
        let doc = document(vec![paragraph(
            10,
            vec![sized_run(
                11,
                "aB",
                24,
                RunProperties {
                    small_caps: Some(true),
                    ..RunProperties::default()
                },
            )],
        )]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let runs = &first_paragraph_lines(&galley).lines[0].runs;
        let sizes: std::collections::BTreeSet<i32> = runs.iter().map(|r| r.size.raw()).collect();
        assert_eq!(
            sizes,
            [180, 240].into_iter().collect(),
            "the lowercase span is 3/4 size (180) and the rest full size (240): {sizes:?}"
        );
    }

    #[test]
    fn a_themed_run_border_paints_the_theme_slot_not_black() {
        use crate::docs::model::v1::{
            BorderEdge, ColorScheme, RgbColor, SchemeColor, ThemeColor, ThemeColorRef,
        };
        let scheme = ColorScheme {
            accent2: SchemeColor::Srgb(RgbColor {
                r: 0x40,
                g: 0x80,
                b: 0xC0,
            }),
            ..ColorScheme::default()
        };
        let defs = Definitions {
            color_scheme: Some(scheme),
            ..Definitions::default()
        };
        let props = RunProperties {
            border: Some(BorderEdge {
                style: "single".to_owned(),
                size_eighth_points: Some(8),
                color: Some(RgbColor {
                    r: 0xFF,
                    g: 0x00,
                    b: 0x00,
                }),
                theme_color: Some(ThemeColor {
                    slot: ThemeColorRef::Accent2,
                    theme_tint: None,
                    theme_shade: None,
                }),
                space_points: None,
            }),
            ..RunProperties::default()
        };
        let doc = Document::new(
            NodeId::from_parts(1, 1).unwrap(),
            vec![paragraph(10, vec![run_node(11, "bordered", props)])],
            defs,
        )
        .unwrap();
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let run = &first_paragraph_lines(&galley).lines[0].runs[0];
        let edge = run
            .decoration
            .border
            .expect("a single-style run border is drawable");
        assert_eq!(
            edge.color,
            [0x40, 0x80, 0xC0, 255],
            "the border's theme slot resolves to its real RGB, flowed end to end"
        );
        assert_ne!(
            edge.color,
            [0, 0, 0, 255],
            "a resolvable theme border colour is not black"
        );
        assert_ne!(
            edge.color,
            [0xFF, 0x00, 0x00, 255],
            "the theme reference wins over the concrete `w:color` fallback"
        );
    }

    #[test]
    fn edge_colour_applies_tint_falls_back_without_a_palette_and_ranks_by_the_resolved_colour() {
        use crate::docs::model::v1::{
            BorderEdge, ColorScheme, RgbColor, SchemeColor, ThemeColor, ThemeColorRef,
        };
        let scheme = ColorScheme {
            accent1: SchemeColor::Srgb(RgbColor { r: 0, g: 0, b: 0 }),
            accent2: SchemeColor::Srgb(RgbColor {
                r: 0xFF,
                g: 0xFF,
                b: 0xFF,
            }),
            ..ColorScheme::default()
        };
        let palette = resolve_palette(&scheme);
        let themed = |slot, tint| BorderEdge {
            style: "single".to_owned(),
            size_eighth_points: Some(8),
            color: Some(RgbColor {
                r: 0x12,
                g: 0x34,
                b: 0x56,
            }),
            theme_color: Some(ThemeColor {
                slot,
                theme_tint: tint,
                theme_shade: None,
            }),
            space_points: None,
        };

        let tinted = themed(ThemeColorRef::Accent1, Some(0x80));
        assert_eq!(
            edge_color(&tinted, Some(&palette)),
            [127, 127, 127, 255],
            "`w:themeTint=80` over a black slot is mid grey, not black"
        );

        assert_eq!(
            edge_color(&tinted, None),
            [0x12, 0x34, 0x56, 255],
            "with no palette the concrete fallback paints, not black"
        );

        let dark = themed(ThemeColorRef::Accent1, None);
        let light = themed(ThemeColorRef::Accent2, None);
        assert!(
            border_rank(&dark, Some(&palette)) > border_rank(&light, Some(&palette)),
            "a black theme slot outranks a white one at equal width and style"
        );
        assert_eq!(
            resolve_edge(&[Some(&light), Some(&dark)], Some(&palette))
                .expect("a visible winner")
                .color,
            [0, 0, 0, 255],
            "the conflict winner is the edge whose resolved colour is darker"
        );
    }

    #[test]
    fn a_theme_colored_run_resolves_to_the_scheme_slot_not_black() {
        use crate::docs::model::v1::{
            Color, ColorScheme, RgbColor, SchemeColor, ThemeColor, ThemeColorRef,
        };
        let scheme = ColorScheme {
            accent1: SchemeColor::Srgb(RgbColor {
                r: 0x11,
                g: 0x22,
                b: 0x33,
            }),
            ..ColorScheme::default()
        };
        let defs = Definitions {
            color_scheme: Some(scheme),
            ..Definitions::default()
        };
        let props = RunProperties {
            color: Some(Color::Theme(ThemeColor {
                slot: ThemeColorRef::Accent1,
                theme_tint: None,
                theme_shade: None,
            })),
            ..RunProperties::default()
        };
        let doc = Document::new(
            NodeId::from_parts(1, 1).unwrap(),
            vec![paragraph(10, vec![run_node(11, "themed", props)])],
            defs,
        )
        .unwrap();
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let run = &first_paragraph_lines(&galley).lines[0].runs[0];
        assert_eq!(
            run.color,
            [0x11, 0x22, 0x33, 255],
            "the theme slot resolves to its real RGB, flowed end to end"
        );
        assert_ne!(
            run.color,
            [0, 0, 0, 255],
            "a resolvable theme color is not black"
        );
    }

    #[test]
    fn a_syscolor_slot_resolves_to_its_last_color() {
        use crate::docs::model::v1::{
            ColorScheme, RgbColor, SchemeColor, SystemColor, ThemeColorRef,
        };
        let scheme = ColorScheme {
            dark1: SchemeColor::System(SystemColor {
                value: "windowText".to_owned(),
                last_color: Some(RgbColor { r: 5, g: 6, b: 7 }),
            }),
            ..ColorScheme::default()
        };
        let palette = resolve_palette(&scheme);
        assert_eq!(
            palette.slot(ThemeColorRef::Dark1),
            [5, 6, 7, 255],
            "a sysClr slot resolves to its recorded lastClr"
        );
    }

    #[test]
    fn tint_lightens_and_shade_darkens_a_theme_color() {
        assert_eq!(
            apply_tint_shade([100, 100, 100, 255], None, Some(0.5)),
            [50, 50, 50, 255]
        );
        assert_eq!(
            apply_tint_shade([100, 100, 100, 255], Some(0.5), None),
            [178, 178, 178, 255]
        );
        assert_eq!(
            apply_tint_shade([12, 34, 56, 255], None, None),
            [12, 34, 56, 255]
        );
    }

    #[test]
    fn an_auto_or_unresolvable_color_is_black() {
        use crate::docs::model::v1::{Color, ThemeColor, ThemeColorRef};
        assert_eq!(run_color(None, None), [0, 0, 0, 255]);
        assert_eq!(
            run_color(
                Some(Color::Theme(ThemeColor {
                    slot: ThemeColorRef::Dark1,
                    theme_tint: None,
                    theme_shade: None,
                })),
                None,
            ),
            [0, 0, 0, 255]
        );
    }

    #[test]
    fn unpainted_text_is_shaped_but_transparent_on_every_run_path() {
        let unpainted = |extra: RunProperties| RunProperties {
            no_text_fill: Some(true),
            color: Some(Color::Rgb(RgbColor { r: 200, g: 0, b: 0 })),
            ..extra
        };
        for (text, properties) in [
            ("plain line", unpainted(RunProperties::default())),
            (
                "Small Caps",
                unpainted(RunProperties {
                    small_caps: Some(true),
                    ..RunProperties::default()
                }),
            ),
            (
                "A中B",
                unpainted(RunProperties {
                    font_hint: Some(crate::docs::model::v1::RunFontHint::EastAsia),
                    ..RunProperties::default()
                }),
            ),
        ] {
            let runs = styled_runs_for(text, properties);
            assert!(!runs.is_empty(), "{text}: the text is laid out");
            for run in &runs {
                assert_eq!(run.color[3], 0, "{text}: painted with no ink");
            }
        }
        let painted = styled_runs_for(
            "visible",
            RunProperties {
                no_text_fill: Some(false),
                ..RunProperties::default()
            },
        );
        assert_eq!(painted[0].color[3], 255, "an explicit fill-on paints");
    }

    #[test]
    fn a_theme_color_shade_resolves_through_run_color() {
        use crate::docs::model::v1::{
            Color, ColorScheme, RgbColor, SchemeColor, ThemeColor, ThemeColorRef,
        };
        let scheme = ColorScheme {
            accent1: SchemeColor::Srgb(RgbColor {
                r: 100,
                g: 100,
                b: 100,
            }),
            ..ColorScheme::default()
        };
        let palette = resolve_palette(&scheme);
        let shaded = run_color(
            Some(Color::Theme(ThemeColor {
                slot: ThemeColorRef::Accent1,
                theme_tint: None,
                theme_shade: Some(0x80),
            })),
            Some(&palette),
        );
        assert_eq!(
            shaded,
            [50, 50, 50, 255],
            "the model tint/shade is wired into apply_tint_shade"
        );
    }

    #[test]
    fn shading_rgba_resolves_a_theme_fill_via_the_palette() {
        use crate::docs::model::v1::{
            ColorScheme, RgbColor, SchemeColor, Shading, ThemeColor, ThemeColorRef,
        };
        let scheme = ColorScheme {
            accent2: SchemeColor::Srgb(RgbColor {
                r: 0x44,
                g: 0x88,
                b: 0xCC,
            }),
            ..ColorScheme::default()
        };
        let palette = resolve_palette(&scheme);
        let shading = Shading {
            fill: None,
            theme_fill: Some(ThemeColor {
                slot: ThemeColorRef::Accent2,
                theme_tint: None,
                theme_shade: None,
            }),
            fill_none: false,
        };
        assert_eq!(
            shading_rgba(&shading, Some(&palette)),
            Some([0x44, 0x88, 0xCC, 255]),
            "a themeFill resolves to the palette slot"
        );
        assert_eq!(
            shading_rgba(&shading, None),
            None,
            "a theme-only fill cannot resolve without a palette"
        );
    }

    #[test]
    fn a_start_end_indent_reduces_the_wrap_width_and_carries_into_box_metrics() {
        use crate::docs::model::v1::{Indentation, Paragraph, ParagraphProperties};
        let text = "Hello world this is a longer paragraph that wraps onto lines";
        let plain = document(vec![paragraph(
            10,
            vec![run_node(11, text, RunProperties::default())],
        )]);
        let indented = document(vec![BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(10, 1).unwrap(),
            properties: ParagraphProperties {
                indentation: Some(Indentation {
                    start_twips: Some(2000),
                    end_twips: Some(2000),
                    ..Indentation::default()
                }),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![run_node(11, text, RunProperties::default())],
        })]);
        let shaper = ParleyShaper::new();
        let width = Twip::from_points(300);
        let plain_lines = {
            let g = build_galley(&plain, &shaper, width);
            let BlockFragment::Paragraph { lines, .. } = &g[0] else {
                panic!()
            };
            lines.lines.len()
        };
        let g = build_galley(&indented, &shaper, width);
        let BlockFragment::Paragraph {
            lines, box_metrics, ..
        } = &g[0]
        else {
            panic!()
        };
        assert_eq!(
            box_metrics.indent_start,
            Twip(2000),
            "the start indent is carried"
        );
        assert_eq!(
            box_metrics.indent_end,
            Twip(2000),
            "the end indent is carried"
        );
        assert!(
            lines.lines.len() > plain_lines,
            "the 4000-twip indent narrows the column so the text wraps into more lines \
             ({} vs {plain_lines})",
            lines.lines.len()
        );
    }

    #[test]
    fn a_highlighted_run_carries_its_resolved_fill_into_the_shaped_run() {
        use crate::docs::model::v1::HighlightColor;
        let props = RunProperties {
            highlight: Some(HighlightColor::Yellow),
            ..RunProperties::default()
        };
        let doc = document(vec![paragraph(10, vec![run_node(11, "lit", props)])]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!();
        };
        assert_eq!(
            lines.lines[0].runs[0].highlight,
            Some([255, 255, 0, 255]),
            "the yellow highlight resolves to RGBA and rides the shaped run"
        );
    }

    #[test]
    fn a_run_shading_fill_carries_into_the_shaped_run_and_paints() {
        use crate::docs::layout::compose::compose_paragraph;
        use crate::docs::layout::display::PaintItem;
        use crate::docs::model::v1::{RgbColor, Shading};
        let props = RunProperties {
            shading: Shading {
                fill: Some(RgbColor {
                    r: 0xCC,
                    g: 0xEE,
                    b: 0xFF,
                }),
                ..Shading::default()
            },
            ..RunProperties::default()
        };
        let doc = document(vec![paragraph(10, vec![run_node(11, "shd", props)])]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!();
        };
        assert_eq!(
            lines.lines[0].runs[0].shading,
            Some([0xCC, 0xEE, 0xFF, 255])
        );
        let list = compose_paragraph(lines, Point::new(Twip::ZERO, Twip::ZERO));
        let rect_before_glyphs = list.items.iter().position(|item| {
            matches!(item, PaintItem::Rect { fill: Some(fill), .. }
                if [fill.r, fill.g, fill.b] == [0xCC, 0xEE, 0xFF])
        });
        let first_glyphs = list
            .items
            .iter()
            .position(|item| matches!(item, PaintItem::Glyphs { .. }));
        assert!(rect_before_glyphs.is_some(), "a shading rect is emitted");
        assert!(
            rect_before_glyphs < first_glyphs,
            "the shading rect paints behind (before) the glyphs"
        );
    }

    #[test]
    fn double_strike_rides_through_shaping_into_the_glyph_run_decoration() {
        let props = RunProperties {
            double_strike: Some(true),
            ..RunProperties::default()
        };
        let doc = document(vec![paragraph(10, vec![run_node(11, "struck", props)])]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!();
        };
        let decoration = lines.lines[0].runs[0].decoration;
        assert!(decoration.double_strike, "double strike survives shaping");
        assert!(
            !decoration.strikethrough,
            "double strike is independent of the single strike"
        );
    }

    #[test]
    fn a_colored_underline_carries_its_color_through_shaping() {
        use crate::docs::model::v1::RgbColor;
        let props = RunProperties {
            underline: Some(true),
            underline_color: Some(RgbColor {
                r: 0xFF,
                g: 0x00,
                b: 0x00,
            }),
            ..RunProperties::default()
        };
        let doc = document(vec![paragraph(10, vec![run_node(11, "link", props)])]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!();
        };
        let decoration = lines.lines[0].runs[0].decoration;
        assert!(decoration.underline);
        assert_eq!(decoration.underline_color, Some([0xFF, 0x00, 0x00, 255]));
    }

    #[test]
    fn hyperlink_and_revision_text_is_collected() {
        use crate::docs::model::v1::{
            Hyperlink, HyperlinkTarget, InternalTarget, Revision, RevisionKind,
        };
        let link = InlineNode::Hyperlink(Box::new(Hyperlink {
            id: NodeId::from_parts(30, 1).unwrap(),
            target: HyperlinkTarget::Internal(InternalTarget {
                anchor: "a".to_owned(),
            }),
            tooltip: None,
            inlines: vec![run_node(31, "linked", RunProperties::default())],
            history: false,
        }));
        let rev = InlineNode::Revision(Box::new(Revision {
            id: NodeId::from_parts(40, 1).unwrap(),
            kind: RevisionKind::Insertion,
            author: None,
            date: None,
            revision_id: None,
            editor_group: None,
            inlines: vec![run_node(41, " inserted", RunProperties::default())],
        }));
        let doc = document(vec![paragraph(10, vec![link, rev])]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!();
        };
        let glyphs: usize = lines
            .lines
            .iter()
            .flat_map(|l| &l.runs)
            .map(|r| r.glyphs.len())
            .sum();
        assert!(
            glyphs >= 12,
            "hyperlink + revision text both shaped (got {glyphs})"
        );
    }

    #[test]
    fn tracked_changes_share_one_projected_text_and_layout_byte_space() {
        use crate::docs::model::v1::{Revision, RevisionKind};

        let revision = |id, run_id, kind, text| {
            InlineNode::Revision(Box::new(Revision {
                id: NodeId::from_parts(id, 1).unwrap(),
                kind,
                author: Some("Reviewer".to_owned()),
                date: None,
                revision_id: Some(id.to_string()),
                editor_group: None,
                inlines: vec![run_node(run_id, text, RunProperties::default())],
            }))
        };
        let inlines = vec![
            run_node(11, "A", RunProperties::default()),
            revision(12, 13, RevisionKind::Deletion, "old"),
            revision(14, 15, RevisionKind::Insertion, "new"),
            revision(16, 17, RevisionKind::MoveFrom, "source"),
            revision(18, 19, RevisionKind::MoveTo, "target"),
            run_node(20, "Z", RunProperties::default()),
        ];
        assert_eq!(
            node_plain_text_with_projection(&inlines, ReviewProjection::Original),
            "AoldsourceZ"
        );
        assert_eq!(
            node_plain_text_with_projection(&inlines, ReviewProjection::Final),
            "AnewtargetZ"
        );
        assert_eq!(node_plain_text(&inlines), "AnewtargetZ");

        let doc = document(vec![paragraph(10, inlines)]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!();
        };
        assert_eq!(
            lines
                .lines
                .last()
                .expect("one shaped line")
                .range
                .end
                .offset,
            "AnewtargetZ".len() as u32,
            "hit-testing and editing offsets end at the projected byte length"
        );
    }

    #[test]
    fn visible_inline_leaf_floor_is_collected() {
        let note = NoteId::new(NodeId::from_parts(101, 1).unwrap());
        let mut definitions = Definitions::default();
        definitions.footnotes.insert(
            note,
            Note {
                blocks: vec![paragraph(
                    102,
                    vec![run_node(103, "note body", RunProperties::default())],
                )],
            },
        );

        let inlines = vec![
            InlineNode::Math(Box::new(Math {
                id: NodeId::from_parts(10, 1).unwrap(),
                omml: "<m:oMath/>".to_owned(),
                text: "x+y".to_owned(),
                expression: None,
            })),
            InlineNode::NoBreakHyphen(NoBreakHyphen {
                id: NodeId::from_parts(11, 1).unwrap(),
            }),
            InlineNode::SoftHyphen(SoftHyphen {
                id: NodeId::from_parts(12, 1).unwrap(),
            }),
            InlineNode::NoteReference(NoteReference {
                id: NodeId::from_parts(13, 1).unwrap(),
                kind: NoteKind::Footnote,
                note,
            }),
            InlineNode::CommentReference(crate::docs::model::v1::CommentReference {
                id: NodeId::from_parts(14, 1).unwrap(),
                comment: CommentId::new(NodeId::from_parts(104, 1).unwrap()),
            }),
        ];

        let items = collected_items(&definitions, &inlines);
        assert_eq!(
            run_texts(&items),
            vec!["[x+y]", "\u{2011}", "\u{00ad}", "1"],
            "visible inline leaves are shaped while comment metadata stays zero-width"
        );
        let note_run = items.iter().find_map(|item| match item {
            FlowItem::Run(run) if run.text == "1" => Some(run),
            _ => None,
        });
        assert!(
            note_run.is_some_and(|run| run.baseline_shift > Twip::ZERO),
            "note references use a superscript marker style"
        );
        assert!(
            items
                .iter()
                .all(|item| !matches!(item, FlowItem::Run(run) if run.text.contains("comment"))),
            "comment references never emit an in-document glyph"
        );
    }

    #[test]
    fn markup_view_bakes_tracked_change_and_comment_markup() {
        use crate::docs::model::v1::{CommentRangeEnd, CommentRangeStart, Revision, RevisionKind};

        let rev = |id: u64, run_id: u64, kind: RevisionKind, text: &str| {
            InlineNode::Revision(Box::new(Revision {
                id: NodeId::from_parts(id, 1).unwrap(),
                kind,
                author: Some("Ada".to_owned()),
                date: None,
                revision_id: None,
                editor_group: None,
                inlines: vec![run_node(run_id, text, RunProperties::default())],
            }))
        };
        let comment = CommentId::new(NodeId::from_parts(50, 1).unwrap());
        let inlines = vec![
            InlineNode::CommentRangeStart(CommentRangeStart {
                id: NodeId::from_parts(60, 1).unwrap(),
                comment,
            }),
            run_node(2, "kept", RunProperties::default()),
            InlineNode::CommentRangeEnd(CommentRangeEnd {
                id: NodeId::from_parts(61, 1).unwrap(),
                comment,
            }),
            rev(10, 3, RevisionKind::Insertion, "ins"),
            rev(11, 4, RevisionKind::Deletion, "del"),
        ];
        let definitions = Definitions::default();

        let editing = collected_items(&definitions, &inlines);
        assert_eq!(
            run_texts(&editing),
            vec!["kept", "ins"],
            "the editing view drops the deletion"
        );
        assert!(
            editing
                .iter()
                .all(|item| !matches!(item, FlowItem::Run(run) if run.highlight.is_some())),
            "no comment highlight in the editing view"
        );

        let items = collected_items_view(&definitions, &inlines, ReviewView::Markup);
        let run = |text: &str| {
            items
                .iter()
                .find_map(|item| match item {
                    FlowItem::Run(run) if run.text == text => Some(run),
                    _ => None,
                })
                .expect("run present")
        };
        assert_eq!(
            run_texts(&items),
            vec!["kept", "ins", "del"],
            "the markup view shows the deleted text"
        );
        assert!(
            run("kept").highlight.is_some(),
            "the comment range is highlighted"
        );
        let ins = run("ins");
        assert!(
            ins.decoration.underline && !ins.decoration.strikethrough,
            "an insertion is underlined, not struck"
        );
        assert_ne!(
            ins.color,
            [0, 0, 0, 255],
            "an insertion is author-colored, not default black"
        );
        let del = run("del");
        assert!(
            del.decoration.strikethrough && !del.decoration.underline,
            "a deletion is struck, not underlined"
        );
        assert_eq!(del.color, ins.color, "the same author gets the same color");
    }

    #[test]
    fn markup_view_draws_moves_with_double_lines() {
        use crate::docs::model::v1::Revision;

        let rev = |id: u64, run: u64, kind: RevisionKind, text: &str| {
            InlineNode::Revision(Box::new(Revision {
                id: NodeId::from_parts(id, 1).unwrap(),
                kind,
                author: Some("Ann".to_owned()),
                date: None,
                revision_id: None,
                editor_group: None,
                inlines: vec![run_node(run, text, RunProperties::default())],
            }))
        };
        let inlines = vec![
            rev(20, 5, RevisionKind::MoveFrom, "from"),
            rev(21, 6, RevisionKind::MoveTo, "to"),
            rev(22, 7, RevisionKind::Deletion, "del"),
        ];
        let definitions = Definitions::default();
        let items = collected_items_view(&definitions, &inlines, ReviewView::Markup);
        let run = |text: &str| {
            items
                .iter()
                .find_map(|item| match item {
                    FlowItem::Run(run) if run.text == text => Some(run),
                    _ => None,
                })
                .expect("run present")
        };
        let from = run("from");
        assert!(
            from.decoration.double_strike && !from.decoration.strikethrough,
            "a move origin is double-struck, not single-struck like a deletion"
        );
        let to = run("to");
        assert!(
            to.decoration.underline && to.decoration.underline_style == UnderlineStyle::Double,
            "a move destination is double-underlined"
        );
        let del = run("del");
        assert!(
            del.decoration.strikethrough && !del.decoration.double_strike,
            "a deletion keeps its single strike"
        );
    }

    #[test]
    fn typed_fraction_is_an_atomic_inline_box_with_a_painted_rule() {
        let math = InlineNode::Math(Box::new(Math {
            id: NodeId::from_parts(12, 1).unwrap(),
            omml: "<m:oMath><m:f/></m:oMath>".to_owned(),
            text: "a/b".to_owned(),
            expression: Some(MathExpression::Fraction {
                numerator: Box::new(MathExpression::Text {
                    value: "a".to_owned(),
                }),
                denominator: Box::new(MathExpression::Text {
                    value: "b".to_owned(),
                }),
            }),
        }));
        let doc = document(vec![paragraph(
            10,
            vec![
                run_node(11, "A", RunProperties::default()),
                math,
                run_node(13, "B", RunProperties::default()),
            ],
        )]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!("expected paragraph");
        };
        assert_eq!(
            lines.lines.len(),
            1,
            "inline math must not force a new line"
        );
        let line = &lines.lines[0];
        assert_eq!(line.rules.len(), 1, "fraction contributes one rule");
        assert!(
            line.runs.len() >= 4,
            "A, numerator, denominator, and B render"
        );
        let math_size = Twip::from_points(11).raw() * 85 / 100;
        assert!(
            line.runs
                .iter()
                .filter(|run| run.size.raw() == math_size)
                .all(|run| { run.glyphs.iter().all(|glyph| glyph.cluster == 1) }),
            "all equation glyphs map to the equation's atomic caret boundary"
        );

        let display = crate::docs::layout::compose::compose_paragraph(
            lines,
            Point::new(Twip::ZERO, Twip::ZERO),
        );
        assert!(display.items.iter().any(|item| matches!(
            item,
            crate::docs::layout::display::PaintItem::Rect { rect, fill: Some(_), stroke: None }
                if rect.size.height == line.rules[0].size.height
        )));
    }

    #[test]
    fn typed_scripts_radicals_and_delimiters_build_nested_math_geometry() {
        let expression = MathExpression::Row {
            children: vec![
                MathExpression::Script {
                    base: Box::new(MathExpression::Text {
                        value: "x".to_owned(),
                    }),
                    subscript: Some(Box::new(MathExpression::Text {
                        value: "i".to_owned(),
                    })),
                    superscript: Some(Box::new(MathExpression::Text {
                        value: "2".to_owned(),
                    })),
                },
                MathExpression::Radical {
                    degree: Some(Box::new(MathExpression::Text {
                        value: "3".to_owned(),
                    })),
                    radicand: Box::new(MathExpression::Text {
                        value: "y".to_owned(),
                    }),
                },
                MathExpression::Delimiter {
                    open: "[".to_owned(),
                    close: "]".to_owned(),
                    content: Box::new(MathExpression::Text {
                        value: "z".to_owned(),
                    }),
                },
            ],
        };
        let definitions = Definitions::default();
        let inlines = [InlineNode::Math(Box::new(Math {
            id: NodeId::from_parts(20, 1).unwrap(),
            omml: "<m:oMath/>".to_owned(),
            text: "xi2√y[z]".to_owned(),
            expression: Some(expression),
        }))];
        let items = collected_items(&definitions, &inlines);
        let [FlowItem::Math { size, runs, rules }] = items.as_slice() else {
            panic!("supported expression should build one math box");
        };
        assert!(size.width > Twip::ZERO && size.height > Twip::ZERO);
        assert!(
            runs.len() >= 8,
            "all nested text and delimiter glyphs render"
        );
        assert_eq!(rules.len(), 1, "the radical contributes its overbar");
        assert!(
            runs.iter().any(|run| run.size < Twip::from_points(11)),
            "scripts and the radical degree use reduced deterministic sizing"
        );

        let doc = document(vec![paragraph(21, inlines.to_vec())]);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!("expected math-only paragraph");
        };
        assert_eq!(lines.lines.len(), 1);
        assert_eq!(lines.lines[0].rules.len(), 1);
        assert!(!lines.lines[0].runs.is_empty());
    }

    fn math_inline(id: u64, text: &str, expression: MathExpression) -> InlineNode {
        InlineNode::Math(Box::new(Math {
            id: NodeId::from_parts(id, 1).unwrap(),
            omml: "<m:oMath/>".to_owned(),
            text: text.to_owned(),
            expression: Some(expression),
        }))
    }

    fn math_box_of(expression: MathExpression) -> (Size, Vec<GlyphRun>, Vec<InlineRule>) {
        let definitions = Definitions::default();
        let inlines = [math_inline(90, "m", expression)];
        let items = collected_items(&definitions, &inlines);
        let [FlowItem::Math { size, runs, rules }] = items.as_slice() else {
            panic!("typed expression must paint a math box, not the placeholder");
        };
        (*size, runs.clone(), rules.clone())
    }

    fn text(value: &str) -> MathExpression {
        MathExpression::Text {
            value: value.to_owned(),
        }
    }

    #[test]
    fn typed_accent_stacks_a_centered_mark_over_the_base() {
        let (size, runs, _) = math_box_of(MathExpression::Accent {
            accent: "^".to_owned(),
            base: Box::new(text("x")),
        });
        assert!(size.width > Twip::ZERO && size.height > Twip::ZERO);
        assert_eq!(runs.len(), 2, "the base and the accent mark both render");
        let ys: std::collections::BTreeSet<i32> =
            runs.iter().map(|run| run.origin.y.raw()).collect();
        assert_eq!(
            ys.len(),
            2,
            "the mark sits on a different row than the base"
        );
    }

    #[test]
    fn typed_bar_adds_an_over_or_under_rule() {
        let (_, _, top_rules) = math_box_of(MathExpression::Bar {
            position: BarPosition::Top,
            base: Box::new(text("x")),
        });
        assert_eq!(top_rules.len(), 1, "an overbar contributes one rule");
        assert_eq!(top_rules[0].origin.y, Twip::ZERO, "the overbar sits on top");

        let (size, _, bot_rules) = math_box_of(MathExpression::Bar {
            position: BarPosition::Bottom,
            base: Box::new(text("x")),
        });
        assert_eq!(bot_rules.len(), 1, "an underbar contributes one rule");
        assert!(
            bot_rules[0].origin.y.raw() > 0,
            "the underbar sits below the base"
        );
        assert!(bot_rules[0].size.width <= size.width && bot_rules[0].size.width > Twip::ZERO);
    }

    #[test]
    fn typed_limit_stacks_a_reduced_limit_under_or_over() {
        let (_, lower_runs, _) = math_box_of(MathExpression::Limit {
            base: Box::new(text("lim")),
            limit: Box::new(text("n")),
            position: LimitPosition::Lower,
        });
        assert!(lower_runs.len() >= 2, "the base and its limit both render");
        assert!(
            lower_runs
                .iter()
                .any(|run| run.size < Twip::from_points(11)),
            "the limit uses reduced deterministic sizing"
        );
        let base_y = lower_runs
            .iter()
            .map(|run| run.origin.y.raw())
            .min()
            .unwrap();
        assert!(
            lower_runs.iter().any(|run| run.origin.y.raw() > base_y),
            "a lower limit sits under the base"
        );
    }

    #[test]
    fn typed_group_char_stacks_a_grouping_glyph() {
        let (size, runs, _) = math_box_of(MathExpression::GroupChar {
            character: String::new(),
            position: GroupPosition::Top,
            base: Box::new(text("x")),
        });
        assert!(size.width > Twip::ZERO && size.height > Twip::ZERO);
        assert!(!runs.is_empty(), "the base renders under the grouping char");
    }

    #[test]
    fn typed_matrix_lays_out_a_grid() {
        use crate::docs::model::v1::MathMatrixRow;
        let (size, runs, _) = math_box_of(MathExpression::Matrix {
            rows: vec![
                MathMatrixRow {
                    cells: vec![text("a"), text("b")],
                },
                MathMatrixRow {
                    cells: vec![text("c"), text("d")],
                },
            ],
        });
        assert!(size.width > Twip::ZERO && size.height > Twip::ZERO);
        assert_eq!(runs.len(), 4, "all four cells render");
        let xs: std::collections::BTreeSet<i32> =
            runs.iter().map(|run| run.origin.x.raw()).collect();
        let ys: std::collections::BTreeSet<i32> =
            runs.iter().map(|run| run.origin.y.raw()).collect();
        assert!(xs.len() >= 2, "two columns occupy distinct x positions");
        assert!(ys.len() >= 2, "two rows occupy distinct y positions");
    }

    #[test]
    fn typed_eq_array_stacks_rows() {
        let (size, runs, _) = math_box_of(MathExpression::EqArray {
            rows: vec![text("a"), text("b")],
        });
        assert!(size.width > Twip::ZERO && size.height > Twip::ZERO);
        assert_eq!(runs.len(), 2, "both rows render");
        assert_ne!(
            runs[0].origin.y.raw(),
            runs[1].origin.y.raw(),
            "the rows stack on distinct y positions"
        );
    }

    #[test]
    fn note_reference_metadata_attaches_to_the_shaped_line() {
        let note = NoteId::new(NodeId::from_parts(201, 1).unwrap());
        let mut definitions = Definitions::default();
        definitions
            .footnotes
            .insert(note, Note { blocks: Vec::new() });
        let doc = document_with_definitions(
            vec![paragraph(
                10,
                vec![
                    run_node(11, "before", RunProperties::default()),
                    InlineNode::NoteReference(NoteReference {
                        id: NodeId::from_parts(12, 1).unwrap(),
                        kind: NoteKind::Footnote,
                        note,
                    }),
                    run_node(13, "after", RunProperties::default()),
                ],
            )],
            definitions,
        );

        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let lines = first_paragraph_lines(&galley);
        assert_eq!(
            lines.lines[0].notes,
            vec![NoteMarker {
                kind: NoteKind::Footnote,
                note
            }],
            "the visible note marker also carries pagination metadata"
        );
    }

    #[test]
    fn note_reference_metadata_flows_inside_a_table_cell() {
        use crate::docs::model::v1::{
            GridColumn, Table, TableCell, TableCellProperties, TableProperties, TableRow,
            TableRowProperties,
        };

        let note = NoteId::new(NodeId::from_parts(301, 1).unwrap());
        let mut definitions = Definitions::default();
        definitions
            .footnotes
            .insert(note, Note { blocks: Vec::new() });
        let cell = TableCell {
            id: NodeId::from_parts(20, 1).unwrap(),
            properties: TableCellProperties::default(),
            blocks: vec![paragraph(
                21,
                vec![
                    run_node(22, "cell", RunProperties::default()),
                    InlineNode::NoteReference(NoteReference {
                        id: NodeId::from_parts(23, 1).unwrap(),
                        kind: NoteKind::Footnote,
                        note,
                    }),
                ],
            )],
        };
        let table = BlockNode::Table(Box::new(Table {
            id: NodeId::from_parts(30, 1).unwrap(),
            grid: vec![GridColumn {
                width_twips: Some(3000),
            }],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![TableRow {
                id: NodeId::from_parts(31, 1).unwrap(),
                properties: TableRowProperties::default(),
                cells: vec![cell],
            }],
        }));
        let doc = document_with_definitions(vec![table], definitions);
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::TableRow { cells, .. } = &galley[0] else {
            panic!("expected table row");
        };
        let BlockFragment::Paragraph { lines, .. } = &cells[0].blocks[0] else {
            panic!("expected flowed cell paragraph");
        };
        assert_eq!(
            lines.lines[0].notes,
            vec![NoteMarker {
                kind: NoteKind::Footnote,
                note
            }],
            "table-cell paragraphs expose note metadata through the shared flow path"
        );
    }

    #[test]
    fn embedded_object_uses_preview_image_or_visible_placeholder() {
        let media = MediaId::new(NodeId::from_parts(201, 1).unwrap());
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rIdPreview".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/preview.png".to_owned(),
            },
        );
        let part = EmbeddedPart {
            relationship_id: "rIdObject".to_owned(),
            relationship_type:
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
                    .to_owned(),
            part_name: "word/charts/chart1.xml".to_owned(),
        };
        let preview = InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
            id: NodeId::from_parts(202, 1).unwrap(),
            kind: EmbeddedKind::Chart,
            part: part.clone(),
            extra_parts: Vec::new(),
            preview: Some(media),
            extent: Extent {
                width_emu: 635_000,
                height_emu: 317_500,
            },
            prog_id: None,
            anchor: None,
            relative_height: None,
        }));
        let placeholder = InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
            id: NodeId::from_parts(203, 1).unwrap(),
            kind: EmbeddedKind::Chart,
            part,
            extra_parts: Vec::new(),
            preview: None,
            extent: Extent {
                width_emu: 635_000,
                height_emu: 317_500,
            },
            prog_id: None,
            anchor: None,
            relative_height: None,
        }));

        let preview_inlines = [preview];
        let preview_items = collected_items(&definitions, &preview_inlines);
        assert!(
            matches!(
                &preview_items[..],
                [FlowItem::Image { media, size, .. }]
                    if media == "word/media/preview.png"
                        && *size == Size::new(Twip(1_000), Twip(500))
            ),
            "an embedded object with a preview uses the existing image pipeline"
        );

        let placeholder_inlines = [placeholder];
        let placeholder_items = collected_items(&definitions, &placeholder_inlines);
        assert_eq!(
            run_texts(&placeholder_items),
            vec!["[chart]"],
            "an embedded object without a preview is visibly represented"
        );
    }

    fn chart_document(
        chart: Option<crate::docs::model::v1::Chart>,
    ) -> (Definitions, Vec<InlineNode>) {
        use crate::docs::model::v1::ChartId;

        let object = NodeId::from_parts(901, 1).unwrap();
        let mut definitions = Definitions::default();
        if let Some(mut chart) = chart {
            chart.object = object;
            definitions
                .charts
                .insert(ChartId::new(NodeId::from_parts(902, 1).unwrap()), chart);
        }
        let inlines = vec![InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
            id: object,
            kind: EmbeddedKind::Chart,
            part: EmbeddedPart {
                relationship_id: "rId4".to_owned(),
                relationship_type:
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
                        .to_owned(),
                part_name: "word/charts/chart1.xml".to_owned(),
            },
            extra_parts: Vec::new(),
            preview: None,
            extent: Extent {
                width_emu: 5_486_400,
                height_emu: 3_200_400,
            },
            prog_id: None,
            anchor: None,
            relative_height: None,
        }))];
        (definitions, inlines)
    }

    fn bar_chart(values: &[&str]) -> crate::docs::model::v1::Chart {
        use crate::docs::model::v1::{
            Axis, AxisKind, AxisPosition, BarDirection, BarGrouping, Chart, ChartCoverage,
            ChartGroup, ChartGroupKind, ChartValue, DataRange, DisplayBlanks, PlotArea, Series,
        };
        Chart {
            font: None,
            chart_retained: Default::default(),
            namespaces: Default::default(),
            space_retained: Default::default(),
            object: NodeId::from_parts(1, 1).unwrap(),
            coverage: ChartCoverage::Partial,
            title: None,
            auto_title_deleted: true,
            plot_area: PlotArea {
                retained: Default::default(),
                groups: vec![ChartGroup {
                    retained: Default::default(),
                    kind: ChartGroupKind::Bar {
                        direction: BarDirection::Column,
                        grouping: BarGrouping::Clustered,
                        gap_width: 150,
                        overlap: -27,
                    },
                    series: vec![Series {
                        index: 0,
                        order: 0,
                        values: DataRange {
                            formula: Some("Sheet1!$B$2:$B$5".to_owned()),
                            point_count: values.len() as u32,
                            points: values
                                .iter()
                                .enumerate()
                                .map(|(i, v)| (i as u32, ChartValue::Number((*v).to_owned())))
                                .collect(),
                            number_format: None,
                        },
                        ..Series::default()
                    }],
                    axis_ids: vec![1, 2],
                    vary_colors: false,
                }],
                axes: vec![
                    Axis {
                        id: 1,
                        kind: AxisKind::Category,
                        position: Some(AxisPosition::Bottom),
                        ..Axis::default()
                    },
                    Axis {
                        id: 2,
                        kind: AxisKind::Value,
                        position: Some(AxisPosition::Left),
                        ..Axis::default()
                    },
                ],
            },
            legend: None,
            plot_visible_only: true,
            display_blanks_as: DisplayBlanks::Gap,
            vary_colors: false,
            external_data: None,
            dirty: false,
        }
    }

    #[test]
    fn a_chart_label_style_becomes_the_run_properties_it_is_shaped_with() {
        use crate::docs::model::v1::{FontName, FontRef, ThemeFont, ThemeFontRef};
        let style = |typeface: Option<&str>| chart::ChartTextStyle {
            size: 1_050,
            bold: true,
            italic: false,
            typeface: typeface.map(str::to_owned),
            color: [10, 20, 30, 255],
        };
        let minor = chart_run_properties(&style(Some("+mn-lt")));
        assert_eq!(minor.size_half_points, Some(21), "10.5 pt");
        assert_eq!(minor.bold, Some(true));
        assert_eq!(
            minor.font_ref_h_ansi,
            Some(FontRef::Theme(ThemeFont {
                slot: ThemeFontRef::MinorHAnsi
            })),
            "a theme reference resolves through the document theme"
        );
        let major = chart_run_properties(&style(Some("+mj-lt")));
        assert_eq!(
            major.font_ref,
            Some(FontRef::Theme(ThemeFont {
                slot: ThemeFontRef::MajorAscii
            }))
        );
        let named = chart_run_properties(&style(Some("Georgia")));
        assert_eq!(
            named.font_ref,
            Some(FontRef::Named(FontName {
                name: "Georgia".to_owned()
            }))
        );
        assert_eq!(chart_run_properties(&style(None)).font_ref, None);
        assert_eq!(chart_run_properties(&style(Some("+zz-lt"))).font_ref, None);
    }

    #[test]
    fn a_projected_chart_flows_as_a_chart_box_reserving_its_authored_extent() {
        let (definitions, inlines) = chart_document(Some(bar_chart(&["1", "2", "3", "4"])));
        let items = collected_items(&definitions, &inlines);
        let [
            FlowItem::Chart {
                size,
                primitives,
                model_len,
            },
        ] = items.as_slice()
        else {
            panic!("a projected chart flows as a chart box, got {items:?}");
        };
        assert_eq!(*size, Size::new(Twip(8_640), Twip(5_040)));
        assert!(
            primitives.len() > 4,
            "the box carries real geometry, not just a frame"
        );
        assert_eq!(
            *model_len,
            "[chart]".len() as u32,
            "the box reports the bytes the `[chart]` run reported, so drawing a \
             chart moves no caret offset (see `FlowItem::Chart`)"
        );
    }

    #[test]
    fn a_floating_chart_leaves_the_line_and_paints_on_the_float_layer() {
        use crate::docs::model::v1::{
            AnchorHorizontal, AnchorVertical, DrawingAnchor, HorizontalPosition, VerticalPosition,
            WrapDistances,
        };
        let (definitions, mut inlines) = chart_document(Some(bar_chart(&["1", "2", "3", "4"])));
        let InlineNode::EmbeddedObject(object) = &mut inlines[0] else {
            unreachable!("the fixture is one chart object");
        };
        object.anchor = Some(DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Margin,
                position: HorizontalPosition::Offset(0),
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Paragraph,
                position: VerticalPosition::Offset(0),
            },
            wrap: WrapMode::Square,
            wrap_text: None,
            wrap_distances: WrapDistances::default(),
            behind_doc: false,
            wrap_polygon: None,
            allow_overlap: true,
        });
        let items = collected_items(&definitions, &inlines);
        assert!(
            !items
                .iter()
                .any(|item| matches!(item, FlowItem::Chart { .. })),
            "a floating chart is not a box on the line, got {items:?}"
        );
        let InlineNode::EmbeddedObject(object) = &inlines[0] else {
            unreachable!("the fixture is one chart object");
        };
        let document = Document::new(
            NodeId::from_parts(900, 1).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: NodeId::from_parts(900, 2).unwrap(),
                properties: ParagraphProperties::default().into(),
                inlines: inlines.clone(),
            })],
            definitions,
        )
        .expect("a floating chart document is valid");
        let primitives = floating_chart_primitives(&document, object, &ParleyShaper::new())
            .expect("the float pass composes the chart");
        assert!(primitives.len() > 4, "real geometry, as in line");
    }

    #[test]
    fn a_chart_with_no_projection_still_paints_its_placeholder() {
        let (definitions, inlines) = chart_document(None);
        let items = collected_items(&definitions, &inlines);
        assert_eq!(
            run_texts(&items),
            vec!["[chart]"],
            "an unprojected chart is still visibly represented, got {items:?}"
        );
        assert!(
            !items
                .iter()
                .any(|item| matches!(item, FlowItem::Chart { .. })),
            "and it does NOT produce an empty chart box"
        );
    }

    #[test]
    fn a_pie_only_chart_paints_sectors_instead_of_the_placeholder() {
        let mut chart = bar_chart(&["1", "2", "3", "4"]);
        chart.plot_area.groups[0].kind = crate::docs::model::v1::ChartGroupKind::Pie {
            first_slice_angle: 0,
        };
        let (definitions, inlines) = chart_document(Some(chart));
        let items = collected_items(&definitions, &inlines);
        assert!(
            run_texts(&items).is_empty(),
            "a painted pie must not ALSO emit the placeholder run, got {items:?}"
        );
        let Some(FlowItem::Chart { primitives, .. }) = items
            .iter()
            .find(|item| matches!(item, FlowItem::Chart { .. }))
        else {
            panic!("a pie chart must flow as a chart box, got {items:?}");
        };
        let curved = primitives
            .iter()
            .filter(|primitive| match primitive {
                crate::docs::layout::text::ChartPrimitive::Path { commands, .. } => {
                    commands.iter().any(|command| {
                        matches!(
                            command,
                            crate::docs::layout::display::PathCommand::CubicTo { .. }
                        )
                    })
                }
                _ => false,
            })
            .count();
        assert_eq!(
            curved, 4,
            "four values must paint four curved sectors, got {curved} in {primitives:?}"
        );
    }

    #[test]
    fn a_doughnut_chart_paints_rings_through_the_same_consumer() {
        let mut chart = bar_chart(&["3", "4", "5"]);
        chart.plot_area.groups[0].kind = crate::docs::model::v1::ChartGroupKind::Doughnut {
            first_slice_angle: 0,
            hole_size: 50,
        };
        let (definitions, inlines) = chart_document(Some(chart));
        let items = collected_items(&definitions, &inlines);
        assert!(
            run_texts(&items).is_empty(),
            "a painted doughnut must not also emit the placeholder, got {items:?}"
        );
        assert!(
            items
                .iter()
                .any(|item| matches!(item, FlowItem::Chart { .. })),
            "a doughnut must flow as a chart box, got {items:?}"
        );
    }

    #[test]
    fn a_projected_chart_with_no_series_keeps_the_placeholder() {
        let mut chart = bar_chart(&["1"]);
        chart.plot_area.groups[0].series.clear();
        let (definitions, inlines) = chart_document(Some(chart));
        assert_eq!(
            run_texts(&collected_items(&definitions, &inlines)),
            vec!["[chart]"]
        );
    }

    #[test]
    fn a_vanished_run_is_not_collected_into_styled_runs() {
        let hidden = RunProperties {
            hidden: Some(true),
            ..RunProperties::default()
        };
        let inlines = vec![
            run_node(1, "shown", RunProperties::default()),
            run_node(2, "secret", hidden),
        ];
        let definitions = Definitions::default();
        let items = collected_items(&definitions, &inlines);
        let runs: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                FlowItem::Run(run) => Some(run),
                _ => None,
            })
            .collect();
        assert_eq!(runs.len(), 1, "only the visible run is collected");
        assert_eq!(&*runs[0].text, "shown");
    }

    #[test]
    fn a_symbol_node_emits_a_mapped_glyph_run() {
        let checkbox = InlineNode::Symbol(Box::new(Symbol {
            id: NodeId::from_parts(9, 1).unwrap(),
            font: "Wingdings 2".to_owned(),
            char: 0xF0A3,
            properties: RunProperties {
                size_half_points: Some(32),
                color: Some(Color::Rgb(crate::docs::model::v1::RgbColor {
                    r: 31,
                    g: 78,
                    b: 121,
                })),
                ..RunProperties::default()
            }
            .into(),
        }));
        let unknown = InlineNode::Symbol(Box::new(Symbol {
            id: NodeId::from_parts(10, 1).unwrap(),
            font: "Wingdings 3".to_owned(),
            char: 0xF0FE,
            properties: RunProperties::default().into(),
        }));
        let inlines = vec![checkbox, unknown];
        let definitions = Definitions::default();
        let items = collected_items(&definitions, &inlines);
        let runs: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                FlowItem::Run(run) => Some(run),
                _ => None,
            })
            .collect();
        assert_eq!(runs.len(), 2, "both symbols emit a glyph run");
        assert_eq!(
            runs[0].size,
            Twip::from_points(16),
            "the symbol keeps its owning run's authored size"
        );
        assert_eq!(runs[0].color, [31, 78, 121, 255]);
        let first = runs[0].text.chars().next().unwrap();
        assert!(
            matches!(first, '\u{25A1}' | '\u{2610}'),
            "checkbox maps to a box glyph, got {first:?}"
        );
        assert_eq!(
            &*runs[1].text, "\u{25A1}",
            "an unmapped symbol falls back to a visible placeholder, not nothing"
        );
    }

    #[test]
    fn a_native_sdt_checkbox_paints_its_state_glyph_not_the_cached_one() {
        use crate::docs::model::v1::{
            InlineSdt, SdtCheckbox, SdtCheckboxSymbol, SdtControlData, SdtControlKind,
            SdtProperties,
        };

        fn checkbox_sdt(
            checked: bool,
            checked_val: &str,
            font: &str,
            unchecked_val: Option<&str>,
            cached_glyph: &str,
        ) -> InlineNode {
            InlineNode::Sdt(Box::new(InlineSdt {
                id: NodeId::from_parts(11, 1).unwrap(),
                properties: SdtProperties {
                    control_kind: Some(SdtControlKind::Checkbox),
                    data: Some(SdtControlData::Checkbox(SdtCheckbox {
                        checked,
                        checked_state: Some(SdtCheckboxSymbol {
                            val: checked_val.to_owned(),
                            font: Some(font.to_owned()),
                        }),
                        unchecked_state: unchecked_val.map(|v| SdtCheckboxSymbol {
                            val: v.to_owned(),
                            font: Some(font.to_owned()),
                        }),
                    })),
                    ..SdtProperties::default()
                },
                inlines: vec![InlineNode::Run(Run {
                    id: NodeId::from_parts(11, 2).unwrap(),
                    properties: RunProperties::default().into(),
                    text: cached_glyph.to_owned(),
                })],
            }))
        }

        let definitions = Definitions::default();
        let glyph = |inline: InlineNode| -> String {
            let items = collected_items(&definitions, std::slice::from_ref(&inline));
            let runs: Vec<_> = items
                .iter()
                .filter_map(|item| match item {
                    FlowItem::Run(run) => Some(run.text.to_string()),
                    _ => None,
                })
                .collect();
            assert_eq!(runs.len(), 1, "a checkbox emits exactly one glyph run");
            runs.into_iter().next().unwrap()
        };

        assert_eq!(
            glyph(checkbox_sdt(
                true,
                "2612",
                "MS Gothic",
                Some("2610"),
                "\u{2610}"
            )),
            "\u{2612}",
            "a checked SDT checkbox paints its checked glyph, not the cached unchecked one"
        );
        assert_eq!(
            glyph(checkbox_sdt(
                false,
                "2612",
                "MS Gothic",
                Some("2610"),
                "\u{2612}"
            )),
            "\u{2610}",
            "an unchecked SDT checkbox paints its unchecked glyph"
        );
        assert_eq!(
            glyph(checkbox_sdt(true, "2611", "MS Gothic", Some("2610"), "z")),
            "\u{2611}",
            "checked state selects checkedState even when the cached glyph is unrelated"
        );
    }

    #[test]
    fn an_sdt_checkbox_without_declared_glyphs_keeps_its_cached_content() {
        use crate::docs::model::v1::{
            InlineSdt, SdtCheckbox, SdtControlData, SdtControlKind, SdtProperties,
        };
        let definitions = Definitions::default();
        let sdt = InlineNode::Sdt(Box::new(InlineSdt {
            id: NodeId::from_parts(12, 1).unwrap(),
            properties: SdtProperties {
                control_kind: Some(SdtControlKind::Checkbox),
                data: Some(SdtControlData::Checkbox(SdtCheckbox {
                    checked: true,
                    checked_state: None,
                    unchecked_state: None,
                })),
                ..SdtProperties::default()
            },
            inlines: vec![InlineNode::Run(Run {
                id: NodeId::from_parts(12, 2).unwrap(),
                properties: RunProperties::default().into(),
                text: "\u{2611}".to_owned(),
            })],
        }));
        let items = collected_items(&definitions, std::slice::from_ref(&sdt));
        let runs: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                FlowItem::Run(run) => Some(run.text.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(
            runs,
            vec!["\u{2611}".to_string()],
            "a checkbox with no declared state glyph keeps its transparent recurse"
        );
    }

    #[test]
    fn a_legacy_checkbox_form_field_paints_a_state_distinct_box_glyph() {
        use crate::docs::model::v1::{Field, FormCheckBox, FormFieldData, FormFieldKind, RgbColor};

        fn checkbox_field(checked: Option<bool>, default: Option<bool>) -> InlineNode {
            InlineNode::Field(Box::new(Field {
                id: NodeId::from_parts(20, 1).unwrap(),
                instruction: " FORMCHECKBOX ".to_owned(),
                kind: crate::docs::model::v1::FieldKind::default(),
                update: Default::default(),
                inlines: vec![InlineNode::Run(Run {
                    id: NodeId::from_parts(20, 2).unwrap(),
                    properties: RunProperties {
                        size_half_points: Some(24),
                        color: Some(Color::Rgb(RgbColor {
                            r: 10,
                            g: 20,
                            b: 30,
                        })),
                        ..RunProperties::default()
                    }
                    .into(),
                    text: String::new(),
                })],
                form: Some(FormFieldData {
                    name: None,
                    enabled: None,
                    calc_on_exit: None,
                    help_text: None,
                    status_text: None,
                    entry_macro: None,
                    exit_macro: None,
                    kind: FormFieldKind::CheckBox(FormCheckBox {
                        size: None,
                        default,
                        checked,
                    }),
                }),
            }))
        }

        let definitions = Definitions::default();
        let glyph = |inline: InlineNode| -> (String, Twip, [u8; 4]) {
            let items = collected_items(&definitions, std::slice::from_ref(&inline));
            let mut runs = items.into_iter().filter_map(|item| match item {
                FlowItem::Run(run) => Some((run.text.to_string(), run.size, run.color)),
                _ => None,
            });
            let run = runs.next().expect("a checkbox emits one glyph run");
            assert!(runs.next().is_none(), "exactly one glyph run");
            run
        };

        let (text, size, color) = glyph(checkbox_field(None, None));
        assert_eq!(text, "\u{25A1}", "unchecked → □");
        assert_eq!(size, Twip::from_points(12), "inherits the field size");
        assert_eq!(color, [10, 20, 30, 255], "inherits the field color");
        assert_eq!(
            glyph(checkbox_field(Some(true), None)).0,
            "\u{2611}",
            "checked → ☑"
        );
        assert_eq!(
            glyph(checkbox_field(None, Some(true))).0,
            "\u{2611}",
            "default checked → ☑"
        );
        assert_eq!(
            glyph(checkbox_field(Some(false), Some(true))).0,
            "\u{25A1}",
            "explicit unchecked wins over a checked default → □"
        );
    }

    #[test]
    fn a_style_sourced_bottom_border_reaches_the_paragraph_fragment_decor() {
        use crate::docs::model::v1::{ParagraphBorders, Style, StyleKind};

        let sid = StyleId::new(NodeId::from_parts(7, 1).unwrap());
        let heading = Style {
            kind: StyleKind::Paragraph,
            is_default: false,
            name: None,
            aliases: None,
            based_on: None,
            next: None,
            link: None,
            hidden: false,
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            q_format: false,
            locked: false,
            paragraph: Some(ParagraphProperties {
                borders: ParagraphBorders {
                    bottom: Some(BorderEdge {
                        style: "single".to_owned(),
                        size_eighth_points: Some(8),
                        color: None,
                        space_points: Some(4),
                        theme_color: None,
                    }),
                    ..ParagraphBorders::default()
                }
                .into(),
                ..ParagraphProperties::default()
            }),
            run: None,
            table: None,
            table_row: None,
            table_cell: None,
            conditional: Vec::new(),
            custom_style: false,
        };
        let mut definitions = Definitions::default();
        definitions.styles.insert(sid, heading);

        let para = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(30, 1).unwrap(),
            properties: ParagraphProperties {
                style_ref: Some(sid),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![run_node(31, "Heading", RunProperties::default())],
        });
        let document =
            Document::new(NodeId::from_parts(1, 1).unwrap(), vec![para], definitions).unwrap();

        let shaper = ParleyShaper::new();
        let galley = build_galley(&document, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { decor, .. } = &galley[0] else {
            panic!("expected a paragraph fragment");
        };
        let bottom = decor
            .borders
            .bottom
            .expect("style-sourced bottom border reaches the fragment decor");
        assert_eq!(bottom.width, Twip(20));
        assert!(
            decor.borders.top.is_none() && decor.borders.start.is_none(),
            "only the declared edge is present"
        );
    }

    #[test]
    fn paragraph_border_space_reaches_the_decor_and_reserves_its_vertical_band() {
        use crate::docs::model::v1::ParagraphBorders;

        let edge = |space| BorderEdge {
            style: "single".to_owned(),
            size_eighth_points: Some(12),
            color: None,
            space_points: Some(space),
            theme_color: None,
        };
        let para = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(30, 1).unwrap(),
            properties: ParagraphProperties {
                borders: ParagraphBorders {
                    top: Some(edge(1)),
                    bottom: Some(edge(2)),
                    start: Some(edge(4)),
                    end: Some(BorderEdge {
                        style: "nil".to_owned(),
                        size_eighth_points: Some(12),
                        color: None,
                        space_points: Some(4),
                        theme_color: None,
                    }),
                    ..ParagraphBorders::default()
                }
                .into(),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![run_node(31, "Framed", RunProperties::default())],
        });
        let document = Document::new(
            NodeId::from_parts(1, 1).unwrap(),
            vec![para],
            Definitions::default(),
        )
        .unwrap();

        let shaper = ParleyShaper::new();
        let galley = build_galley(&document, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph {
            decor, box_metrics, ..
        } = &galley[0]
        else {
            panic!("expected a paragraph fragment");
        };
        assert_eq!(decor.space.top, Twip(20), "w:space=1 on the top edge");
        assert_eq!(decor.space.bottom, Twip(40), "w:space=2 on the bottom edge");
        assert_eq!(decor.space.start, Twip(80), "w:space=4 on the leading edge");
        assert_eq!(
            decor.space.end,
            Twip::ZERO,
            "an edge resolved away opens no padding"
        );
        assert_eq!(
            (box_metrics.space_before, box_metrics.space_after),
            (Twip(50), Twip(70)),
            "the top and bottom bands are reserved in the paragraph's box"
        );
        assert_eq!(
            (box_metrics.indent_start, box_metrics.indent_end),
            (Twip::ZERO, Twip::ZERO),
            "the leading/trailing bands are NOT reserved — Word draws them into \
             the margin so bordered text stays aligned with unbordered text"
        );
    }

    #[test]
    fn a_vanished_run_produces_no_glyphs() {
        let shaper = ParleyShaper::new();

        let visible_only = document(vec![paragraph(
            10,
            vec![run_node(11, "shown", RunProperties::default())],
        )]);
        let g_visible = build_galley(&visible_only, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph {
            lines: visible_lines,
            ..
        } = &g_visible[0]
        else {
            panic!("expected a paragraph fragment");
        };
        let visible_glyphs: usize = visible_lines
            .lines
            .iter()
            .flat_map(|l| &l.runs)
            .map(|r| r.glyphs.len())
            .sum();

        let with_hidden = document(vec![paragraph(
            20,
            vec![
                run_node(21, "shown", RunProperties::default()),
                run_node(
                    22,
                    "invisible",
                    RunProperties {
                        hidden: Some(true),
                        ..RunProperties::default()
                    },
                ),
            ],
        )]);
        let g_hidden = build_galley(&with_hidden, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph {
            lines: hidden_lines,
            ..
        } = &g_hidden[0]
        else {
            panic!("expected a paragraph fragment");
        };
        let hidden_glyphs: usize = hidden_lines
            .lines
            .iter()
            .flat_map(|l| &l.runs)
            .map(|r| r.glyphs.len())
            .sum();

        assert!(visible_glyphs > 0, "the visible run shaped to glyphs");
        assert_eq!(
            hidden_glyphs, visible_glyphs,
            "the w:vanish run added no glyphs"
        );
    }

    #[test]
    fn inherited_vanish_is_suppressed_but_direct_false_restores_visibility() {
        use crate::docs::model::v1::DocumentDefaults;

        let definitions = Definitions {
            document_defaults: Some(DocumentDefaults {
                paragraph: None,
                run: Some(RunProperties {
                    hidden: Some(true),
                    ..RunProperties::default()
                }),
            }),
            ..Definitions::default()
        };
        let inherited_hidden = Document::new(
            NodeId::from_parts(1, 1).unwrap(),
            vec![paragraph(
                10,
                vec![run_node(11, "inherited secret", RunProperties::default())],
            )],
            definitions.clone(),
        )
        .unwrap();
        let direct_visible = Document::new(
            NodeId::from_parts(2, 1).unwrap(),
            vec![paragraph(
                20,
                vec![run_node(
                    21,
                    "shown",
                    RunProperties {
                        hidden: Some(false),
                        ..RunProperties::default()
                    },
                )],
            )],
            definitions,
        )
        .unwrap();
        let shaper = ParleyShaper::new();

        let glyph_count = |document: &Document| {
            build_galley(document, &shaper, Twip::from_points(400))
                .iter()
                .filter_map(|fragment| match fragment {
                    BlockFragment::Paragraph { lines, .. } => Some(lines),
                    BlockFragment::TableRow { .. } => None,
                })
                .flat_map(|lines| &lines.lines)
                .flat_map(|line| &line.runs)
                .map(|run| run.glyphs.len())
                .sum::<usize>()
        };

        assert_eq!(
            glyph_count(&inherited_hidden),
            0,
            "docDefaults w:vanish must suppress an otherwise unformatted run"
        );
        assert!(
            glyph_count(&direct_visible) > 0,
            "direct w:vanish=false must override the inherited hidden value"
        );
    }

    fn named_font(name: &str) -> RunProperties {
        use crate::docs::model::v1::{FontName, FontRef};
        RunProperties {
            font_ref: Some(FontRef::Named(FontName {
                name: name.to_owned(),
            })),
            ..RunProperties::default()
        }
    }

    use crate::docs::model::v1::{
        BorderEdge, CellMargins, GridColumn, HeightRule, RgbColor, RowHeight, Shading, Table,
        TableBorders, TableCell, TableCellProperties, TableProperties, TableRow as ModelRow,
        TableRowProperties, TableWidth,
    };

    fn node(id: u64) -> NodeId {
        NodeId::from_parts(id, 1).unwrap()
    }

    fn text_cell(id: u64, props: TableCellProperties, text: &str) -> TableCell {
        TableCell {
            id: node(id),
            properties: props,
            blocks: vec![paragraph(
                id + 1000,
                vec![run_node(id + 2000, text, RunProperties::default())],
            )],
        }
    }

    fn edge(style: &str, sz: u32) -> BorderEdge {
        BorderEdge {
            style: style.to_owned(),
            size_eighth_points: Some(sz),
            color: None,
            space_points: None,
            theme_color: None,
        }
    }

    fn colored_edge(style: &str, sz: u32, color: RgbColor) -> BorderEdge {
        BorderEdge {
            color: Some(color),
            ..edge(style, sz)
        }
    }

    fn flow_single_row(table: Table, width: Twip) -> BlockFragment {
        let shaper = ParleyShaper::new();
        let mut galley = build_galley(
            &document(vec![BlockNode::Table(Box::new(table))]),
            &shaper,
            width,
        );
        galley.remove(0)
    }

    fn flow_table_rows(table: Table, width: Twip) -> Vec<BlockFragment> {
        let shaper = ParleyShaper::new();
        build_galley(
            &document(vec![BlockNode::Table(Box::new(table))]),
            &shaper,
            width,
        )
    }

    #[test]
    fn solver_honors_a_preferred_table_width_and_distributes_the_extra() {
        let cols = [
            ColumnConstraint {
                grid: Some(2000),
                min: 100,
                preferred: 2000,
            },
            ColumnConstraint {
                grid: Some(2000),
                min: 100,
                preferred: 2000,
            },
        ];
        let w = solve_column_widths(
            &cols,
            WidthSpec::Dxa(8000),
            10_000,
            TableLayout::Autofit,
            MeasureFit::Bleed,
        );
        assert_eq!(
            w.iter().sum::<i32>(),
            8000,
            "columns sum to the preferred width"
        );
        assert_eq!(w, vec![4000, 4000], "the extra space is shared evenly");
    }

    #[test]
    fn solver_resolves_a_percentage_width_against_the_available_width() {
        let cols = [
            ColumnConstraint {
                grid: None,
                min: 1,
                preferred: 3000,
            },
            ColumnConstraint {
                grid: None,
                min: 1,
                preferred: 3000,
            },
        ];
        let w = solve_column_widths(
            &cols,
            WidthSpec::Pct(5000),
            10_000,
            TableLayout::Autofit,
            MeasureFit::Bleed,
        );
        assert_eq!(w.iter().sum::<i32>(), 10_000, "the table fills the width");
        let half = solve_column_widths(
            &cols,
            WidthSpec::Pct(2500),
            10_000,
            TableLayout::Autofit,
            MeasureFit::Bleed,
        );
        assert_eq!(half.iter().sum::<i32>(), 5000);
    }

    #[test]
    fn solver_keeps_a_column_at_its_minimum_content_width() {
        let cols = [
            ColumnConstraint {
                grid: None,
                min: 2500,
                preferred: 3000,
            },
            ColumnConstraint {
                grid: None,
                min: 200,
                preferred: 3000,
            },
        ];
        let w = solve_column_widths(
            &cols,
            WidthSpec::Dxa(4000),
            10_000,
            TableLayout::Autofit,
            MeasureFit::Bleed,
        );
        assert_eq!(w.iter().sum::<i32>(), 4000);
        assert!(
            w[0] >= 2500,
            "the narrow-min column keeps its minimum: {w:?}"
        );
    }

    #[test]
    fn solver_fits_an_over_wide_table_to_the_measure_without_crushing_a_column() {
        const MEASURE: i32 = 5_400;
        const MIN: i32 = 500;
        let cols: Vec<ColumnConstraint> = (0..4)
            .map(|_| ColumnConstraint {
                grid: Some(3_240),
                min: MIN,
                preferred: 3_240,
            })
            .collect();

        let bleed = solve_column_widths(
            &cols,
            WidthSpec::Dxa(12_960),
            MEASURE,
            TableLayout::Autofit,
            MeasureFit::Bleed,
        );
        assert_eq!(
            bleed.iter().sum::<i32>(),
            12_960,
            "on paper the author's `w:tblW` stands and the table bleeds into the margin: {bleed:?}"
        );

        for (name, widths) in [
            (
                "an explicit dxa width",
                solve_column_widths(
                    &cols,
                    WidthSpec::Dxa(12_960),
                    MEASURE,
                    TableLayout::Autofit,
                    MeasureFit::Fit,
                ),
            ),
            (
                "a declared grid under a fixed layout",
                solve_column_widths(
                    &cols,
                    WidthSpec::Auto,
                    MEASURE,
                    TableLayout::Fixed,
                    MeasureFit::Fit,
                ),
            ),
        ] {
            assert_eq!(
                widths.iter().sum::<i32>(),
                MEASURE,
                "a reflowed table must fit the {MEASURE}-twip measure, not {widths:?} ({name})"
            );
            for (index, width) in widths.iter().enumerate() {
                assert!(
                    *width >= MIN,
                    "column {index} was crushed to {width} twips, below its {MIN}-twip content \
                     minimum: {widths:?} ({name})"
                );
            }
        }
    }

    #[test]
    fn solver_fixed_layout_uses_the_grid_verbatim() {
        let cols = [
            ColumnConstraint {
                grid: Some(3000),
                min: 100,
                preferred: 3000,
            },
            ColumnConstraint {
                grid: Some(5000),
                min: 100,
                preferred: 5000,
            },
        ];
        let w = solve_column_widths(
            &cols,
            WidthSpec::Auto,
            12_000,
            TableLayout::Fixed,
            MeasureFit::Bleed,
        );
        assert_eq!(w, vec![3000, 5000], "fixed layout keeps the declared grid");
    }

    fn aligned_one_cell_table(alignment: Alignment, bidi_visual: bool) -> Table {
        Table {
            id: node(45),
            grid: vec![GridColumn {
                width_twips: Some(3000),
            }],
            grid_change: None,
            properties: TableProperties {
                tbl_bidi_visual: bidi_visual,
                alignment: Some(alignment),
                width: Some(TableWidth::dxa(3000)),
                layout: Some(TableLayout::Fixed),
                indent_twips: Some(600),
                ..TableProperties::default()
            },
            rows: vec![ModelRow {
                id: node(46),
                properties: TableRowProperties::default(),
                cells: vec![text_cell(47, TableCellProperties::default(), "cell")],
            }],
        }
    }

    #[test]
    fn table_alignment_maps_logical_edges_for_ltr_and_bidi_visual() {
        let x = |alignment, bidi_visual| {
            let BlockFragment::TableRow { cells, .. } =
                flow_single_row(aligned_one_cell_table(alignment, bidi_visual), Twip(9000))
            else {
                panic!("expected a table row");
            };
            cells[0].x
        };

        assert_eq!(x(Alignment::Start, false), Twip(600));
        assert_eq!(x(Alignment::Center, false), Twip(3000));
        assert_eq!(x(Alignment::End, false), Twip(6000));
        assert_eq!(x(Alignment::Start, true), Twip(5400));
        assert_eq!(x(Alignment::Center, true), Twip(3000));
        assert_eq!(x(Alignment::End, true), Twip(0));
    }

    #[test]
    fn row_alignment_overrides_the_table_alignment_without_changing_its_grid() {
        let mut table = aligned_one_cell_table(Alignment::End, false);
        table.rows.push(ModelRow {
            id: node(48),
            properties: TableRowProperties {
                alignment: Some(Alignment::Center),
                ..TableRowProperties::default()
            },
            cells: vec![text_cell(49, TableCellProperties::default(), "override")],
        });

        let rows = flow_table_rows(table, Twip(9000));
        let positions: Vec<(Twip, Twip)> = rows
            .iter()
            .map(|row| match row {
                BlockFragment::TableRow { cells, .. } => (cells[0].x, cells[0].width),
                BlockFragment::Paragraph { .. } => panic!("expected table rows"),
            })
            .collect();
        assert_eq!(
            positions,
            vec![(Twip(6000), Twip(3000)), (Twip(3000), Twip(3000))]
        );
    }

    fn two_column_spacing_table(spacing: i32, row_override: Option<i32>) -> Table {
        Table {
            id: node(50),
            grid: vec![
                GridColumn {
                    width_twips: Some(2000),
                },
                GridColumn {
                    width_twips: Some(4000),
                },
            ],
            grid_change: None,
            properties: TableProperties {
                width: Some(TableWidth::dxa(6000)),
                layout: Some(TableLayout::Fixed),
                cell_spacing_twips: Some(spacing),
                ..TableProperties::default()
            },
            rows: vec![ModelRow {
                id: node(51),
                properties: TableRowProperties {
                    cell_spacing_twips: row_override,
                    ..TableRowProperties::default()
                },
                cells: vec![
                    text_cell(52, TableCellProperties::default(), "A"),
                    text_cell(53, TableCellProperties::default(), "B"),
                ],
            }],
        }
    }

    #[test]
    fn cell_spacing_is_carved_inside_fixed_grid_tracks_with_row_precedence() {
        let geometry = |table: Table| {
            let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
                panic!("expected a table row");
            };
            cells
                .iter()
                .map(|cell| (cell.x, cell.width, cell.cell_spacing))
                .collect::<Vec<_>>()
        };

        let table_spacing = geometry(two_column_spacing_table(240, None));
        assert_eq!(table_spacing[0].0, Twip(120));
        assert_eq!(table_spacing[0].1, Twip(1760));
        assert_eq!(table_spacing[1].0, Twip(2120));
        assert_eq!(table_spacing[1].1, Twip(3760));
        assert_eq!(
            table_spacing[1].0 - (table_spacing[0].0 + table_spacing[0].1),
            Twip(240)
        );
        assert_eq!(
            table_spacing[1].0 + table_spacing[1].1 + table_spacing[1].2.end,
            Twip(6000),
            "spacing does not enlarge the solved table"
        );

        let row_spacing = geometry(two_column_spacing_table(240, Some(480)));
        assert_eq!(row_spacing[0].0, Twip(240));
        assert_eq!(row_spacing[0].1, Twip(1520));
        assert_eq!(row_spacing[1].0, Twip(2240));
        assert_eq!(row_spacing[1].1, Twip(3520));
    }

    #[test]
    fn cell_spacing_contributes_to_row_height_but_not_the_cell_content_box() {
        let BlockFragment::TableRow {
            cells: plain,
            height: plain_height,
            ..
        } = flow_single_row(two_column_spacing_table(0, None), Twip(9000))
        else {
            panic!("expected a table row");
        };
        let BlockFragment::TableRow {
            cells: spaced,
            height: spaced_height,
            ..
        } = flow_single_row(two_column_spacing_table(240, None), Twip(9000))
        else {
            panic!("expected a table row");
        };

        assert_eq!(spaced_height - plain_height, Twip(240));
        assert_eq!(
            spaced[0].box_height(spaced_height),
            plain[0].box_height(plain_height)
        );
        assert_eq!(spaced[0].cell_spacing.top, Twip(120));
        assert_eq!(spaced[0].cell_spacing.bottom, Twip(120));
    }

    #[test]
    fn exact_row_clamps_excessive_vertical_spacing_inside_its_box() {
        let mut table = two_column_spacing_table(240, None);
        table.rows[0].properties.height = RowHeight {
            value_twips: Some(100),
            rule: Some(HeightRule::Exact),
        };
        let BlockFragment::TableRow {
            cells,
            height,
            clip,
            ..
        } = flow_single_row(table, Twip(9000))
        else {
            panic!("expected a table row");
        };
        assert_eq!(height, Twip(100));
        assert!(clip);
        assert_eq!(cells[0].box_height(height), Twip(1));
        assert_eq!(
            cells[0].cell_spacing.top + cells[0].box_height(height) + cells[0].cell_spacing.bottom,
            height
        );
    }

    #[test]
    fn separated_cells_keep_abutting_and_outer_table_borders_distinct() {
        let red = RgbColor { r: 255, g: 0, b: 0 };
        let blue = RgbColor { r: 0, g: 0, b: 255 };
        let green = RgbColor { r: 0, g: 128, b: 0 };
        let mut table = two_column_spacing_table(240, None);
        table.properties.borders = TableBorders {
            start: Some(colored_edge("single", 24, green)),
            end: Some(colored_edge("single", 24, green)),
            inside_v: Some(colored_edge("single", 8, green)),
            ..TableBorders::default()
        };
        table.rows[0].cells[0].properties.borders.end = Some(colored_edge("single", 16, red));
        table.rows[0].cells[1].properties.borders.start = Some(colored_edge("double", 24, blue));

        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a table row");
        };
        assert_eq!(
            cells[0].borders.end.map(|edge| edge.color),
            Some([255, 0, 0, 255])
        );
        assert_eq!(
            cells[1].borders.start.map(|edge| edge.color),
            Some([0, 0, 255, 255])
        );
        assert_eq!(
            cells[0].table_borders.start.map(|edge| edge.color),
            Some([0, 128, 0, 255])
        );
        assert_eq!(
            cells[1].table_borders.end.map(|edge| edge.color),
            Some([0, 128, 0, 255])
        );
    }

    #[test]
    fn bidi_visual_reflects_cell_spacing_around_a_grid_span() {
        let mut table = two_column_spacing_table(241, None);
        table.properties.tbl_bidi_visual = true;
        table.properties.alignment = Some(Alignment::End);
        table.grid = vec![
            GridColumn {
                width_twips: Some(1000),
            },
            GridColumn {
                width_twips: Some(2000),
            },
            GridColumn {
                width_twips: Some(3000),
            },
        ];
        table.rows[0].cells[0].properties.grid_span = Some(2);

        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a table row");
        };
        assert_eq!((cells[0].x, cells[0].width), (Twip(3121), Twip(2759)));
        assert_eq!((cells[1].x, cells[1].width), (Twip(121), Twip(2759)));
        assert_eq!(cells[0].x - (cells[1].x + cells[1].width), Twip(241));
        assert_eq!(cells[0].cell_spacing.start, Twip(121));
        assert_eq!(cells[0].cell_spacing.end, Twip(120));
    }

    #[test]
    fn excessive_cell_spacing_keeps_a_bounded_cell_box() {
        let BlockFragment::TableRow { cells, .. } =
            flow_single_row(two_column_spacing_table(10_000, None), Twip(9000))
        else {
            panic!("expected a table row");
        };
        assert_eq!(cells[0].width, Twip(1));
        assert_eq!(cells[1].width, Twip(1));
        assert!(cells[0].x.raw() >= 0);
        assert!(cells[1].x.raw() + cells[1].width.raw() <= 6000);
    }

    #[test]
    fn bidi_visual_mirrors_unequal_grid_ranges_margins_and_vertical_borders() {
        let leading = RgbColor { r: 255, g: 0, b: 0 };
        let trailing = RgbColor { r: 0, g: 0, b: 255 };
        let first = TableCellProperties {
            margins: CellMargins {
                start_twips: Some(111),
                end_twips: Some(222),
                ..CellMargins::default()
            },
            borders: TableBorders {
                start: Some(colored_edge("single", 8, leading)),
                end: Some(colored_edge("double", 24, trailing)),
                ..TableBorders::default()
            },
            ..TableCellProperties::default()
        };
        let table = Table {
            id: node(70),
            grid: vec![
                GridColumn {
                    width_twips: Some(1000),
                },
                GridColumn {
                    width_twips: Some(2000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            grid_change: None,
            properties: TableProperties {
                tbl_bidi_visual: true,
                alignment: Some(Alignment::End),
                layout: Some(TableLayout::Fixed),
                ..TableProperties::default()
            },
            rows: vec![ModelRow {
                id: node(71),
                properties: TableRowProperties::default(),
                cells: vec![
                    text_cell(72, first, "logical first"),
                    text_cell(73, TableCellProperties::default(), "middle"),
                    text_cell(74, TableCellProperties::default(), "logical last"),
                ],
            }],
        };

        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(8000)) else {
            panic!("expected a table row");
        };
        assert_eq!(
            cells
                .iter()
                .map(|cell| (cell.x, cell.width))
                .collect::<Vec<_>>(),
            vec![
                (Twip(5000), Twip(1000)),
                (Twip(3000), Twip(2000)),
                (Twip(0), Twip(3000)),
            ]
        );
        assert_eq!(
            (cells[0].margins.start, cells[0].margins.end),
            (Twip(222), Twip(111))
        );
        assert_eq!(
            cells[0].borders.end.map(|edge| edge.color),
            Some([255, 0, 0, 255])
        );
        assert_eq!(
            cells[0].borders.start.map(|edge| edge.color),
            Some([0, 0, 255, 255])
        );
    }

    #[test]
    fn bidi_visual_reflects_a_grid_span_as_one_physical_box() {
        let table = Table {
            id: node(80),
            grid: vec![
                GridColumn {
                    width_twips: Some(1000),
                },
                GridColumn {
                    width_twips: Some(2000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            grid_change: None,
            properties: TableProperties {
                tbl_bidi_visual: true,
                alignment: Some(Alignment::End),
                layout: Some(TableLayout::Fixed),
                ..TableProperties::default()
            },
            rows: vec![ModelRow {
                id: node(81),
                properties: TableRowProperties::default(),
                cells: vec![
                    text_cell(
                        82,
                        TableCellProperties {
                            grid_span: Some(2),
                            ..TableCellProperties::default()
                        },
                        "logical columns one and two",
                    ),
                    text_cell(83, TableCellProperties::default(), "logical column three"),
                ],
            }],
        };

        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(8000)) else {
            panic!("expected a table row");
        };
        assert_eq!(
            cells
                .iter()
                .map(|cell| (cell.x, cell.width))
                .collect::<Vec<_>>(),
            vec![(Twip(3000), Twip(3000)), (Twip(0), Twip(3000))]
        );
    }

    fn no_wrap_table(props: TableCellProperties) -> Table {
        Table {
            id: node(700),
            properties: TableProperties::default(),
            grid: Vec::new(),
            grid_change: None,
            rows: vec![TableRow {
                id: node(701),
                properties: TableRowProperties::default(),
                cells: vec![
                    text_cell(10, props, "Wrapping this phrase would be wrong"),
                    text_cell(
                        20,
                        TableCellProperties::default(),
                        "a second cell competing for the same width",
                    ),
                ],
            }],
        }
    }

    fn first_cell_width_and_lines(table: Table) -> (Twip, usize) {
        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(4000)) else {
            panic!("expected a table row");
        };
        let BlockFragment::Paragraph { lines, .. } = &cells[0].blocks[0] else {
            panic!("expected a paragraph in the first cell");
        };
        (cells[0].width, lines.lines.len())
    }

    #[test]
    fn a_no_wrap_cell_is_given_a_column_wide_enough_for_its_unwrapped_content() {
        let (narrow, control_lines) =
            first_cell_width_and_lines(no_wrap_table(TableCellProperties::default()));
        assert!(
            control_lines > 1,
            "the control cell must actually wrap for this guard to mean anything, \
             got {control_lines} line(s) in {narrow:?}"
        );

        let (wide, no_wrap_lines) =
            first_cell_width_and_lines(no_wrap_table(TableCellProperties {
                no_wrap: true,
                ..TableCellProperties::default()
            }));
        let required = Twip(3653 + 108 + 108);
        assert!(
            wide >= required,
            "a w:noWrap column must fit the unwrapped content ({required:?}), got {wide:?}"
        );
        assert!(
            wide > narrow,
            "noWrap must widen the column: {narrow:?} -> {wide:?}"
        );
        assert!(
            no_wrap_lines < control_lines,
            "noWrap must reduce wrapping: {control_lines} -> {no_wrap_lines} line(s)"
        );
    }

    #[test]
    fn no_wrap_is_ignored_for_rotated_text_and_for_an_absolute_cell_width() {
        let (narrow, _) = first_cell_width_and_lines(no_wrap_table(TableCellProperties::default()));

        for direction in [TextDirection::TbRl, TextDirection::BtLr] {
            let (turned, _) = first_cell_width_and_lines(no_wrap_table(TableCellProperties {
                text_direction: Some(direction),
                ..TableCellProperties::default()
            }));
            let (width, _) = first_cell_width_and_lines(no_wrap_table(TableCellProperties {
                no_wrap: true,
                text_direction: Some(direction),
                ..TableCellProperties::default()
            }));
            assert_eq!(
                width, turned,
                "{direction:?} is rotated, so noWrap must not widen the column"
            );
            assert!(
                turned < narrow,
                "{direction:?}: turned text runs along the row, so it no longer asks its \
                 column for its length ({turned:?} vs the horizontal {narrow:?})"
            );
        }

        let (width, _) = first_cell_width_and_lines(no_wrap_table(TableCellProperties {
            no_wrap: true,
            width: Some(TableWidth::dxa(1200)),
            ..TableCellProperties::default()
        }));
        assert_eq!(
            width, narrow,
            "an authored dxa width wins over noWrap, so the column is unchanged"
        );
    }

    #[test]
    fn bidi_visual_reflects_segmented_horizontal_borders() {
        let thin = ResolvedEdge {
            color: [255, 0, 0, 255],
            width: Twip(10),
            pattern: BorderPattern::Solid,
        };
        let thick = ResolvedEdge {
            color: [0, 0, 255, 255],
            width: Twip(30),
            pattern: BorderPattern::Double,
        };
        let mut margins = CellContentMargins {
            start: Twip(100),
            end: Twip(200),
            ..CellContentMargins::default()
        };
        let mut borders = CellBorders {
            start: Some(thin),
            end: Some(thick),
            top_segments: vec![
                ResolvedBorderSegment {
                    offset: Twip(100),
                    length: Twip(200),
                    edge: thin,
                },
                ResolvedBorderSegment {
                    offset: Twip(400),
                    length: Twip(300),
                    edge: thick,
                },
            ],
            ..CellBorders::default()
        };
        let mut table_borders = CellBorders {
            start: Some(thin),
            end: Some(thick),
            ..CellBorders::default()
        };

        mirror_cell_geometry(&mut margins, &mut borders, &mut table_borders, Twip(1000));

        assert_eq!((margins.start, margins.end), (Twip(200), Twip(100)));
        assert_eq!((borders.start, borders.end), (Some(thick), Some(thin)));
        assert_eq!(
            (table_borders.start, table_borders.end),
            (Some(thick), Some(thin))
        );
        assert_eq!(
            borders.top_segments,
            vec![
                ResolvedBorderSegment {
                    offset: Twip(300),
                    length: Twip(300),
                    edge: thick,
                },
                ResolvedBorderSegment {
                    offset: Twip(700),
                    length: Twip(200),
                    edge: thin,
                },
            ]
        );
    }

    #[test]
    fn preferred_cell_width_grows_its_column() {
        let table = Table {
            id: node(50),
            grid: Vec::new(),
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![ModelRow {
                id: node(51),
                properties: TableRowProperties::default(),
                cells: vec![
                    text_cell(
                        60,
                        TableCellProperties {
                            width: Some(TableWidth::dxa(4000)),
                            ..TableCellProperties::default()
                        },
                        "a",
                    ),
                    text_cell(61, TableCellProperties::default(), "b"),
                ],
            }],
        };
        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a row");
        };
        assert!(
            cells[0].width.raw() >= 3500,
            "the preferred tcW width is honored: {}",
            cells[0].width.raw()
        );
        assert!(
            cells[0].width.raw() > cells[1].width.raw(),
            "the wide-preferred column is wider than its neighbor"
        );
    }

    #[test]
    fn a_narrow_column_grows_to_fit_its_content() {
        let long_word = "Supercalifragilisticexpialidocious";
        let table = Table {
            id: node(50),
            grid: vec![
                GridColumn {
                    width_twips: Some(200),
                },
                GridColumn {
                    width_twips: Some(4000),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![ModelRow {
                id: node(51),
                properties: TableRowProperties::default(),
                cells: vec![
                    text_cell(60, TableCellProperties::default(), long_word),
                    text_cell(61, TableCellProperties::default(), "x"),
                ],
            }],
        };
        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a row");
        };
        assert!(
            cells[0].width.raw() > 200,
            "the narrow column grew past its tiny declared width: {}",
            cells[0].width.raw()
        );
    }

    #[test]
    fn modeled_inline_boxes_contribute_to_cell_intrinsic_widths() {
        use crate::docs::model::v1::{
            Drawing, Field, InlineSdt, SdtProperties, TextBox, TextBoxBodyProperties, TextBoxInsets,
        };

        fn measure(definitions: &Definitions, inlines: Vec<InlineNode>) -> (i32, i32) {
            let resolver = FontResolver::new();
            let mut report = FontResolutionReport::new();
            let ctx = FlowCtx {
                fit: MeasureFit::Bleed,
                review_view: ReviewView::Editing,
                resolver: &resolver,
                scheme: definitions.font_scheme.as_ref(),
                declared_fonts: &DeclaredFamilies::default(),
                report: &mut report,
                default_tab: crate::docs::layout::tabs::DEFAULT_TAB_STOP,
                media: &definitions.media,
                palette: None,
                cascade: StyleCascade::new(definitions),
                para_style: None,
                table_style: None,
                sections: &definitions.sections,
                definitions,
                numbering: NumberingState::new(),
                folds: &FoldSet::EMPTY,
                suppress_above_level: None,
                resume_snapshot: None,
                text_scale: 100_000,
                line_spacing_reduction: 0,
                line_grid: None,
                table_depth: 0,
                paragraph_float_exclusions: None,
                note_label: None,
                note_labels: None,
                chart_index: ChartIndex::default(),
            };
            block_intrinsic(&[paragraph(700, inlines)], &ParleyShaper::new(), &ctx, None)
        }

        let media = MediaId::new(node(701));
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rIdImage".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/intrinsic.png".to_owned(),
            },
        );
        let picture = InlineNode::Sdt(Box::new(InlineSdt {
            id: node(714),
            properties: SdtProperties::default(),
            inlines: vec![InlineNode::Drawing(Box::new(Drawing {
                hyperlink: None,
                opacity: None,
                id: node(702),
                media,
                extent: Some(Extent {
                    width_emu: 1_905_000,
                    height_emu: 635_000,
                }),
                descr: None,
                crop: None,
                border: None,
                flip_h: false,
                flip_v: false,
                rotation: None,
            }))],
        }));
        let preview = InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
            id: node(703),
            kind: EmbeddedKind::Chart,
            part: EmbeddedPart {
                relationship_id: "rIdChart".to_owned(),
                relationship_type: "chart".to_owned(),
                part_name: "word/charts/chart1.xml".to_owned(),
            },
            extra_parts: Vec::new(),
            preview: Some(media),
            extent: Extent {
                width_emu: 1_587_500,
                height_emu: 635_000,
            },
            prog_id: None,
            anchor: None,
            relative_height: None,
        }));
        let math = InlineNode::Math(Box::new(Math {
            id: node(704),
            omml: "<m:oMath/>".to_owned(),
            text: "fraction".to_owned(),
            expression: Some(MathExpression::Fraction {
                numerator: Box::new(MathExpression::Text {
                    value: "numerator".to_owned(),
                }),
                denominator: Box::new(MathExpression::Text {
                    value: "denominator".to_owned(),
                }),
            }),
        }));
        let field = InlineNode::Field(Box::new(Field {
            id: node(705),
            instruction: "DOCPROPERTY Title".to_owned(),
            kind: crate::docs::model::v1::FieldKind::parse("DOCPROPERTY Title"),
            inlines: vec![run_node(
                706,
                "cached-field-result",
                RunProperties::default(),
            )],
            form: None,
            update: Default::default(),
        }));
        let authored_box = InlineNode::TextBox(Box::new(TextBox {
            hyperlink: None,
            id: node(707),
            anchor: None,
            relative_height: None,
            extent: Some(Extent {
                width_emu: 1_397_000,
                height_emu: 635_000,
            }),
            fill: None,
            border: None,
            body_properties: TextBoxBodyProperties::default(),
            blocks: vec![paragraph(
                708,
                vec![run_node(709, "boxed", RunProperties::default())],
            )],
            shadow: None,
        }));
        let widthless_box = InlineNode::TextBox(Box::new(TextBox {
            hyperlink: None,
            id: node(710),
            anchor: None,
            relative_height: None,
            extent: None,
            fill: None,
            border: None,
            body_properties: TextBoxBodyProperties {
                insets: TextBoxInsets {
                    left_emu: 63_500,
                    right_emu: 63_500,
                    top_emu: 0,
                    bottom_emu: 0,
                },
                ..TextBoxBodyProperties::default()
            },
            blocks: vec![paragraph(
                711,
                vec![run_node(
                    712,
                    "widthless-box-content",
                    RunProperties::default(),
                )],
            )],
            shadow: None,
        }));

        assert!(measure(&definitions, vec![picture]).0 >= 3_000);
        assert!(measure(&definitions, vec![preview]).0 >= 2_500);
        let math_width = measure(&definitions, vec![math]);
        assert!(math_width.0 > 1 && math_width.1 >= math_width.0);
        let field_width = measure(&definitions, vec![field]);
        assert!(field_width.0 > 1 && field_width.1 >= field_width.0);
        let authored_width = measure(&definitions, vec![authored_box]);
        assert!(authored_width.0 >= 2_200 && authored_width.1 >= 2_200);
        let inner_width = measure(
            &definitions,
            vec![run_node(
                713,
                "widthless-box-content",
                RunProperties::default(),
            )],
        );
        let widthless_width = measure(&definitions, vec![widthless_box]);
        assert!(widthless_width.0 >= inner_width.0.saturating_add(200));
        assert!(widthless_width.1 >= inner_width.1.saturating_add(200));
    }

    #[test]
    fn inline_picture_intrinsic_width_grows_an_autofit_table_column() {
        use crate::docs::model::v1::Drawing;

        let media = MediaId::new(node(720));
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rIdImage".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/autofit.png".to_owned(),
            },
        );
        let object_cell = TableCell {
            id: node(721),
            properties: TableCellProperties::default(),
            blocks: vec![paragraph(
                722,
                vec![InlineNode::Drawing(Box::new(Drawing {
                    hyperlink: None,
                    opacity: None,
                    id: node(723),
                    media,
                    extent: Some(Extent {
                        width_emu: 1_905_000,
                        height_emu: 635_000,
                    }),
                    descr: None,
                    crop: None,
                    border: None,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                }))],
            )],
        };
        let table = Table {
            id: node(724),
            grid: vec![
                GridColumn {
                    width_twips: Some(200),
                },
                GridColumn {
                    width_twips: Some(200),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![ModelRow {
                id: node(725),
                properties: TableRowProperties::default(),
                cells: vec![
                    object_cell,
                    text_cell(726, TableCellProperties::default(), "x"),
                ],
            }],
        };
        let doc = document_with_definitions(vec![BlockNode::Table(Box::new(table))], definitions);
        let galley = build_galley(&doc, &ParleyShaper::new(), Twip(6_000));
        let BlockFragment::TableRow { cells, .. } = &galley[0] else {
            panic!("expected a table row");
        };
        assert!(
            cells[0].width.raw() >= 3_000,
            "the 3000-twip picture must participate in auto-fit: {:?}",
            cells
                .iter()
                .map(|cell| cell.width.raw())
                .collect::<Vec<_>>()
        );
        assert!(cells[0].width > cells[1].width);
    }

    #[test]
    fn grid_span_spans_the_covered_columns() {
        let table = Table {
            id: node(50),
            grid: vec![
                GridColumn {
                    width_twips: Some(3000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![ModelRow {
                id: node(51),
                properties: TableRowProperties::default(),
                cells: vec![text_cell(
                    60,
                    TableCellProperties {
                        grid_span: Some(2),
                        ..TableCellProperties::default()
                    },
                    "spanning header",
                )],
            }],
        };
        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a row");
        };
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].grid_span, 2);
        assert_eq!(cells[0].x, Twip::ZERO);
        assert_eq!(cells[0].width, Twip(6000), "the cell spans both columns");
    }

    #[test]
    fn table_indent_offsets_the_cells() {
        let table = Table {
            id: node(50),
            grid: vec![
                GridColumn {
                    width_twips: Some(3000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            grid_change: None,
            properties: TableProperties {
                indent_twips: Some(1000),
                ..TableProperties::default()
            },
            rows: vec![ModelRow {
                id: node(51),
                properties: TableRowProperties::default(),
                cells: vec![
                    text_cell(60, TableCellProperties::default(), "a"),
                    text_cell(61, TableCellProperties::default(), "b"),
                ],
            }],
        };
        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a row");
        };
        assert_eq!(cells[0].x, Twip(1000), "w:tblInd offsets the first cell");
        assert_eq!(cells[1].x, Twip(4000), "the second cell follows the indent");
    }

    fn one_cell_table(props: TableRowProperties, text: &str) -> Table {
        Table {
            id: node(50),
            grid: vec![GridColumn {
                width_twips: Some(3000),
            }],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![ModelRow {
                id: node(51),
                properties: props,
                cells: vec![text_cell(60, TableCellProperties::default(), text)],
            }],
        }
    }

    #[test]
    fn a_cambria_run_resolves_to_the_caladea_face_and_is_reported() {
        use crate::docs::layout::resolve::Disposition;
        let doc = document(vec![paragraph(
            10,
            vec![run_node(11, "Body text", named_font("Cambria"))],
        )]);
        let shaper = ParleyShaper::new();
        let (galley, report) = build_galley_with_report(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!();
        };
        let subs: Vec<_> = report.substitutions().collect();
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].resolved_family, "Caladea");
        assert_eq!(subs[0].disposition, Disposition::MetricCompatible);
        #[cfg(not(feature = "system-fonts"))]
        assert_eq!(
            lines.lines[0].runs[0].font,
            crate::docs::layout::fonts::CALADEA.face_id(false, false),
            "Cambria shapes and renders as the Caladea face"
        );
        let _ = lines;
    }

    #[test]
    fn an_unknown_family_is_reported_as_a_fallback() {
        use crate::docs::layout::resolve::Disposition;
        let doc = document(vec![paragraph(
            10,
            vec![run_node(11, "text", named_font("No Such Font"))],
        )]);
        let shaper = ParleyShaper::new();
        let (_galley, report) = build_galley_with_report(&doc, &shaper, Twip::from_points(400));
        let subs: Vec<_> = report.substitutions().collect();
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].requested, "No Such Font");
        assert_eq!(subs[0].disposition, Disposition::Fallback);
    }

    #[test]
    fn a_run_without_a_declared_family_reports_nothing() {
        let doc = document(vec![paragraph(
            10,
            vec![run_node(11, "plain", RunProperties::default())],
        )]);
        let shaper = ParleyShaper::new();
        let (_galley, report) = build_galley_with_report(&doc, &shaper, Twip::from_points(400));
        assert!(
            report.is_empty(),
            "an undeclared family is not a substitution"
        );
    }

    #[test]
    fn at_least_row_height_grows_to_the_stated_minimum() {
        let props = TableRowProperties {
            height: RowHeight {
                value_twips: Some(6000),
                rule: Some(HeightRule::AtLeast),
            },
            ..TableRowProperties::default()
        };
        let row = flow_single_row(one_cell_table(props, "short"), Twip(9000));
        assert_eq!(
            row.height(),
            Twip(6000),
            "atLeast holds the row to its stated height when content is shorter"
        );
    }

    #[test]
    fn exact_row_height_is_fixed_and_clips_overflow() {
        let props = TableRowProperties {
            height: RowHeight {
                value_twips: Some(300),
                rule: Some(HeightRule::Exact),
            },
            ..TableRowProperties::default()
        };
        let table = one_cell_table(
            props,
            "This is a fairly long sentence that wraps across several lines in a narrow column.",
        );
        let BlockFragment::TableRow { height, clip, .. } = flow_single_row(table, Twip(9000))
        else {
            panic!("expected a row");
        };
        assert_eq!(height, Twip(300), "exact pins the row height");
        assert!(clip, "content taller than an exact row is clipped");
    }

    #[test]
    fn vertical_merge_owns_content_height_and_closing_border_by_grid_range() {
        let blue = RgbColor { r: 0, g: 0, b: 255 };
        let red = RgbColor { r: 255, g: 0, b: 0 };
        let table = Table {
            id: node(500),
            grid: vec![
                GridColumn {
                    width_twips: Some(1200),
                },
                GridColumn {
                    width_twips: Some(1200),
                },
                GridColumn {
                    width_twips: Some(1200),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![
                ModelRow {
                    id: node(501),
                    properties: TableRowProperties {
                        header: true,
                        ..TableRowProperties::default()
                    },
                    cells: vec![
                        text_cell(510, TableCellProperties::default(), "left top"),
                        text_cell(
                            511,
                            TableCellProperties {
                                grid_span: Some(2),
                                vertical_merge: Some(VerticalMerge::Restart),
                                ..TableCellProperties::default()
                            },
                            "The merged cell owns enough wrapped content to constrain the sum of both physical rows.",
                        ),
                    ],
                },
                ModelRow {
                    id: node(502),
                    properties: TableRowProperties::default(),
                    cells: vec![
                        text_cell(520, TableCellProperties::default(), "left bottom"),
                        text_cell(
                            521,
                            TableCellProperties {
                                grid_span: Some(2),
                                vertical_merge: Some(VerticalMerge::Continue),
                                borders: TableBorders {
                                    bottom: Some(edge("single", 4)),
                                    ..TableBorders::default()
                                },
                                ..TableCellProperties::default()
                            },
                            "continuation content must not render",
                        ),
                    ],
                },
                ModelRow {
                    id: node(503),
                    properties: TableRowProperties::default(),
                    cells: vec![
                        text_cell(530, TableCellProperties::default(), "left after"),
                        text_cell(
                            531,
                            TableCellProperties {
                                borders: TableBorders {
                                    top: Some(colored_edge("double", 24, blue)),
                                    ..TableBorders::default()
                                },
                                ..TableCellProperties::default()
                            },
                            "after one",
                        ),
                        text_cell(
                            532,
                            TableCellProperties {
                                borders: TableBorders {
                                    top: Some(colored_edge("dotted", 12, red)),
                                    ..TableBorders::default()
                                },
                                ..TableCellProperties::default()
                            },
                            "after two",
                        ),
                    ],
                },
            ],
        };

        let rows = flow_table_rows(table, Twip(3600));
        let [
            BlockFragment::TableRow {
                cells: top,
                height: top_height,
                header: top_header,
                merge_keep_next,
                ..
            },
            BlockFragment::TableRow {
                cells: bottom,
                height: bottom_height,
                header: bottom_header,
                ..
            },
            BlockFragment::TableRow { .. },
        ] = rows.as_slice()
        else {
            panic!("expected three table rows");
        };

        let merged_height = match top[1].vertical_merge {
            CellVerticalMerge::Restart { height } => height,
            other => panic!("expected a merge restart, got {other:?}"),
        };
        assert_eq!(merged_height, *top_height + *bottom_height);
        assert!(
            merged_height.raw() >= top[1].occupied_height().raw(),
            "the merged content constrains the sum of covered row heights"
        );
        assert_eq!(bottom[1].vertical_merge, CellVerticalMerge::Continue);
        assert!(
            bottom[1].blocks.is_empty(),
            "the continuation cell owns no independently rendered content"
        );
        assert_eq!((top[1].x, top[1].width), (bottom[1].x, bottom[1].width));
        assert!(*merge_keep_next, "the merge boundary is page-local");
        assert!(
            !*top_header && !*bottom_header,
            "a merge crossing from a header row into body rows cannot repeat partially"
        );
        assert_eq!(
            top[1].borders.bottom,
            Some(ResolvedEdge {
                color: [0, 0, 255, 255],
                width: Twip(60),
                pattern: BorderPattern::Double,
            }),
            "the merged box closes with the final continuation's bottom edge"
        );
        let [first, second] = top[1].borders.bottom_segments.as_slice() else {
            panic!("the closing side keeps two independently styled segments")
        };
        assert_eq!(first.offset, Twip::ZERO);
        assert_eq!(first.length, second.offset);
        assert_eq!(first.length + second.length, top[1].width);
        assert_eq!(
            (first.edge.color, first.edge.width, first.edge.pattern),
            ([0, 0, 255, 255], Twip(60), BorderPattern::Double)
        );
        assert_eq!(
            (second.edge.color, second.edge.width, second.edge.pattern),
            ([255, 0, 0, 255], Twip(30), BorderPattern::Dotted),
            "the restart copies the closing continuation's styled subsegments"
        );
    }

    #[test]
    fn a_range_mismatched_vertical_continuation_remains_an_ordinary_visible_cell() {
        let table = Table {
            id: node(600),
            grid: vec![
                GridColumn {
                    width_twips: Some(1200),
                },
                GridColumn {
                    width_twips: Some(1200),
                },
                GridColumn {
                    width_twips: Some(1200),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![
                ModelRow {
                    id: node(601),
                    properties: TableRowProperties::default(),
                    cells: vec![
                        text_cell(610, TableCellProperties::default(), "left"),
                        text_cell(
                            611,
                            TableCellProperties {
                                grid_span: Some(2),
                                vertical_merge: Some(VerticalMerge::Restart),
                                ..TableCellProperties::default()
                            },
                            "restart over two columns",
                        ),
                    ],
                },
                ModelRow {
                    id: node(602),
                    properties: TableRowProperties::default(),
                    cells: vec![
                        text_cell(620, TableCellProperties::default(), "left"),
                        text_cell(
                            621,
                            TableCellProperties {
                                vertical_merge: Some(VerticalMerge::Continue),
                                ..TableCellProperties::default()
                            },
                            "mismatched continuation stays visible",
                        ),
                        text_cell(622, TableCellProperties::default(), "right"),
                    ],
                },
            ],
        };

        let rows = flow_table_rows(table, Twip(3600));
        let [
            BlockFragment::TableRow {
                cells: top,
                merge_keep_next,
                ..
            },
            BlockFragment::TableRow { cells: bottom, .. },
        ] = rows.as_slice()
        else {
            panic!("expected two table rows");
        };
        assert_eq!(top[1].vertical_merge, CellVerticalMerge::None);
        assert_eq!(bottom[1].vertical_merge, CellVerticalMerge::None);
        assert!(
            !bottom[1].blocks.is_empty(),
            "malformed producer content is not silently hidden"
        );
        assert!(!merge_keep_next);
    }

    #[test]
    fn overlapping_merge_constraints_publish_only_final_row_heights() {
        let merge = |id, role, text| {
            text_cell(
                id,
                TableCellProperties {
                    vertical_merge: Some(role),
                    ..TableCellProperties::default()
                },
                text,
            )
        };
        let table = Table {
            id: node(700),
            grid: vec![
                GridColumn {
                    width_twips: Some(1000),
                },
                GridColumn {
                    width_twips: Some(1000),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![
                ModelRow {
                    id: node(701),
                    properties: TableRowProperties::default(),
                    cells: vec![
                        merge(710, VerticalMerge::Restart, "short"),
                        merge(
                            711,
                            VerticalMerge::Restart,
                            "A much taller second merge wraps over many lines and grows a physical row shared with the first merge.",
                        ),
                    ],
                },
                ModelRow {
                    id: node(702),
                    properties: TableRowProperties::default(),
                    cells: vec![
                        merge(720, VerticalMerge::Continue, "ignored"),
                        merge(721, VerticalMerge::Continue, "ignored"),
                    ],
                },
                ModelRow {
                    id: node(703),
                    properties: TableRowProperties::default(),
                    cells: vec![
                        text_cell(730, TableCellProperties::default(), "ordinary"),
                        merge(731, VerticalMerge::Continue, "ignored"),
                    ],
                },
            ],
        };

        let rows = flow_table_rows(table, Twip(2000));
        let heights: Vec<Twip> = rows.iter().map(BlockFragment::height).collect();
        let BlockFragment::TableRow { cells: origins, .. } = &rows[0] else {
            unreachable!()
        };
        assert_eq!(
            origins[0].vertical_merge,
            CellVerticalMerge::Restart {
                height: heights[0] + heights[1]
            },
            "the shorter merge observes growth caused by the overlapping taller merge"
        );
        assert_eq!(
            origins[1].vertical_merge,
            CellVerticalMerge::Restart {
                height: heights[0] + heights[1] + heights[2]
            }
        );
    }

    #[test]
    fn all_exact_rows_clip_merged_content_to_their_authored_total() {
        let exact = TableRowProperties {
            height: RowHeight {
                value_twips: Some(100),
                rule: Some(HeightRule::Exact),
            },
            ..TableRowProperties::default()
        };
        let table = Table {
            id: node(800),
            grid: vec![GridColumn {
                width_twips: Some(1200),
            }],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![
                ModelRow {
                    id: node(801),
                    properties: exact.clone(),
                    cells: vec![text_cell(
                        810,
                        TableCellProperties {
                            vertical_merge: Some(VerticalMerge::Restart),
                            ..TableCellProperties::default()
                        },
                        "This merged content is deliberately much taller than two exact one-hundred-twip rows.",
                    )],
                },
                ModelRow {
                    id: node(802),
                    properties: exact,
                    cells: vec![text_cell(
                        820,
                        TableCellProperties {
                            vertical_merge: Some(VerticalMerge::Continue),
                            ..TableCellProperties::default()
                        },
                        "ignored",
                    )],
                },
            ],
        };

        let rows = flow_table_rows(table, Twip(1200));
        let BlockFragment::TableRow {
            cells,
            height,
            clip,
            ..
        } = &rows[0]
        else {
            unreachable!()
        };
        assert_eq!(*height, Twip(100));
        assert!(*clip);
        assert_eq!(
            cells[0].vertical_merge,
            CellVerticalMerge::Restart { height: Twip(200) }
        );
        assert_eq!(rows[1].height(), Twip(100));
    }

    #[test]
    fn border_conflict_resolution_picks_the_higher_precedence_edge() {
        let cell0 = TableCell {
            id: node(60),
            properties: TableCellProperties {
                borders: TableBorders {
                    end: Some(edge("single", 4)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            },
            blocks: vec![paragraph(
                160,
                vec![run_node(260, "a", RunProperties::default())],
            )],
        };
        let cell1 = TableCell {
            id: node(61),
            properties: TableCellProperties {
                borders: TableBorders {
                    start: Some(edge("double", 24)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            },
            blocks: vec![paragraph(
                161,
                vec![run_node(261, "b", RunProperties::default())],
            )],
        };
        let table = Table {
            id: node(50),
            grid: vec![
                GridColumn {
                    width_twips: Some(3000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![ModelRow {
                id: node(51),
                properties: TableRowProperties::default(),
                cells: vec![cell0, cell1],
            }],
        };
        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a row");
        };
        let winner = ResolvedEdge {
            color: [0, 0, 0, 255],
            width: Twip(60),
            pattern: BorderPattern::Double,
        };
        assert_eq!(
            cells[0].borders.end,
            Some(winner),
            "the shared edge shows the double border on cell 0"
        );
        assert_eq!(
            cells[1].borders.start,
            Some(winner),
            "and the same winner on cell 1"
        );
    }

    #[test]
    fn common_border_tokens_map_to_typed_paint_patterns() {
        assert_eq!(border_pattern("single"), BorderPattern::Solid);
        assert_eq!(border_pattern("double"), BorderPattern::Double);
        assert_eq!(border_pattern("dotted"), BorderPattern::Dotted);
        assert_eq!(border_pattern("dashSmallGap"), BorderPattern::Dashed);
        assert_eq!(border_pattern("dotDash"), BorderPattern::DotDash);
        assert_eq!(border_pattern("dashDotStroked"), BorderPattern::DotDash);
        assert_eq!(border_pattern("dotDotDash"), BorderPattern::DotDotDash);
        assert_eq!(
            border_pattern("apples"),
            BorderPattern::Solid,
            "art-border tokens keep the documented deterministic fallback"
        );
    }

    #[test]
    fn every_broken_line_style_ranks_alike_in_a_border_conflict() {
        let edge = |style: &str| BorderEdge {
            style: style.to_owned(),
            size_eighth_points: Some(8),
            color: None,
            space_points: None,
            theme_color: None,
        };
        let broken = [
            "dashed",
            "dashSmallGap",
            "dotted",
            "dotDash",
            "dashDotStroked",
            "dotDotDash",
        ];
        for style in broken {
            for other in broken {
                assert_eq!(
                    border_rank(&edge(style), None),
                    border_rank(&edge(other), None),
                    "{style} and {other} are both visible broken lines of one width, so \
                     neither may outrank the other"
                );
            }
            assert!(
                border_rank(&edge(style), None) > border_rank(&edge("nil"), None),
                "{style} must outrank an invisible edge"
            );
        }
    }

    #[test]
    fn paragraph_cache_hash_includes_the_resolved_border_pattern() {
        let shape = ShapeInputs {
            items: &[],
            tab_stops: &[],
            default_tab: Twip(720),
            constraints: LineConstraints::default(),
        };
        let decor = |pattern| ParagraphDecor {
            borders: BlockBorders {
                bottom: Some(ResolvedEdge {
                    color: [0, 0, 0, 255],
                    width: Twip(20),
                    pattern,
                }),
                ..BlockBorders::default()
            },
            width: Twip(5000),
            ..ParagraphDecor::default()
        };
        let solid = paragraph_hash(
            node(1),
            &shape,
            BoxMetrics::default(),
            BreakControl::default(),
            decor(BorderPattern::Solid),
            None,
            None,
        );
        let dashed = paragraph_hash(
            node(1),
            &shape,
            BoxMetrics::default(),
            BreakControl::default(),
            decor(BorderPattern::Dashed),
            None,
            None,
        );
        assert_ne!(
            solid, dashed,
            "a style-only border edit cannot reuse stale paragraph paint"
        );
    }

    #[test]
    fn a_stronger_table_border_overrides_a_missing_cell_border() {
        let table = Table {
            id: node(50),
            grid: vec![GridColumn {
                width_twips: Some(3000),
            }],
            grid_change: None,
            properties: TableProperties {
                borders: TableBorders {
                    top: Some(edge("single", 8)),
                    ..TableBorders::default()
                },
                ..TableProperties::default()
            },
            rows: vec![ModelRow {
                id: node(51),
                properties: TableRowProperties::default(),
                cells: vec![text_cell(60, TableCellProperties::default(), "a")],
            }],
        };
        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a row");
        };
        let top = cells[0].borders.top.expect("the table top border applies");
        assert_eq!(top.width, Twip(20), "sz 8 eighth-points = 20 twips");
    }

    #[test]
    fn a_direct_cell_border_is_derived_before_the_table_fallback() {
        let table = Table {
            id: node(50),
            grid: vec![GridColumn {
                width_twips: Some(3000),
            }],
            grid_change: None,
            properties: TableProperties {
                borders: TableBorders {
                    top: Some(edge("double", 24)),
                    ..TableBorders::default()
                },
                ..TableProperties::default()
            },
            rows: vec![ModelRow {
                id: node(51),
                properties: TableRowProperties::default(),
                cells: vec![text_cell(
                    60,
                    TableCellProperties {
                        borders: TableBorders {
                            top: Some(edge("single", 4)),
                            ..TableBorders::default()
                        },
                        ..TableCellProperties::default()
                    },
                    "direct",
                )],
            }],
        };
        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a row");
        };
        assert_eq!(
            cells[0].borders.top.map(|border| border.width),
            Some(Twip(10)),
            "the direct cell edge wins before the table edge enters conflict resolution"
        );
    }

    #[test]
    fn table_outer_and_inside_horizontal_borders_apply_to_the_correct_rows() {
        let red = RgbColor { r: 255, g: 0, b: 0 };
        let blue = RgbColor { r: 0, g: 0, b: 255 };
        let green = RgbColor { r: 0, g: 128, b: 0 };
        let table = Table {
            id: node(50),
            grid: vec![GridColumn {
                width_twips: Some(3000),
            }],
            grid_change: None,
            properties: TableProperties {
                borders: TableBorders {
                    top: Some(colored_edge("single", 8, red)),
                    inside_h: Some(colored_edge("single", 4, blue)),
                    bottom: Some(colored_edge("single", 12, green)),
                    ..TableBorders::default()
                },
                ..TableProperties::default()
            },
            rows: vec![
                ModelRow {
                    id: node(51),
                    properties: TableRowProperties::default(),
                    cells: vec![text_cell(60, TableCellProperties::default(), "top")],
                },
                ModelRow {
                    id: node(52),
                    properties: TableRowProperties::default(),
                    cells: vec![text_cell(61, TableCellProperties::default(), "bottom")],
                },
            ],
        };

        let rows = flow_table_rows(table, Twip(9000));
        let [
            BlockFragment::TableRow {
                cells: top_cells, ..
            },
            BlockFragment::TableRow {
                cells: bottom_cells,
                ..
            },
        ] = rows.as_slice()
        else {
            panic!("expected two table rows");
        };

        assert_eq!(
            top_cells[0].borders.top,
            Some(ResolvedEdge {
                color: [255, 0, 0, 255],
                width: Twip(20),
                pattern: BorderPattern::Solid,
            }),
            "only the first row receives the table top border"
        );
        let inside = Some(ResolvedEdge {
            color: [0, 0, 255, 255],
            width: Twip(10),
            pattern: BorderPattern::Solid,
        });
        assert_eq!(top_cells[0].borders.bottom, inside);
        assert_eq!(
            bottom_cells[0].borders.top, inside,
            "both sides of the shared row boundary resolve to insideH"
        );
        assert_eq!(
            bottom_cells[0].borders.bottom,
            Some(ResolvedEdge {
                color: [0, 128, 0, 255],
                width: Twip(30),
                pattern: BorderPattern::Solid,
            }),
            "only the final row receives the table bottom border"
        );
    }

    #[test]
    fn a_cells_horizontal_borders_are_paid_for_once_each() {
        let red = RgbColor { r: 255, g: 0, b: 0 };
        let blue = RgbColor { r: 0, g: 0, b: 255 };
        let green = RgbColor { r: 0, g: 128, b: 0 };
        let table = Table {
            id: node(50),
            grid: vec![GridColumn {
                width_twips: Some(3000),
            }],
            grid_change: None,
            properties: TableProperties {
                borders: TableBorders {
                    top: Some(colored_edge("single", 8, red)),
                    inside_h: Some(colored_edge("single", 4, blue)),
                    bottom: Some(colored_edge("single", 12, green)),
                    ..TableBorders::default()
                },
                ..TableProperties::default()
            },
            rows: vec![
                ModelRow {
                    id: node(51),
                    properties: TableRowProperties::default(),
                    cells: vec![text_cell(60, TableCellProperties::default(), "top")],
                },
                ModelRow {
                    id: node(52),
                    properties: TableRowProperties::default(),
                    cells: vec![text_cell(61, TableCellProperties::default(), "bottom")],
                },
            ],
        };

        let rows = flow_table_rows(table, Twip(9000));
        let [
            BlockFragment::TableRow {
                cells: top_cells,
                height: top_height,
                ..
            },
            BlockFragment::TableRow {
                cells: bottom_cells,
                height: bottom_height,
                ..
            },
        ] = rows.as_slice()
        else {
            panic!("expected two table rows");
        };

        assert_eq!(top_cells[0].border_reserve.top, Twip(20));
        assert_eq!(
            top_cells[0].border_reserve.bottom,
            Twip::ZERO,
            "the shared boundary is charged to the row below, not twice"
        );
        assert!(
            top_cells[0].borders.bottom.is_some(),
            "…and that is despite the edge being resolved onto this cell too, \
             which is exactly how the double charge would arise"
        );
        assert_eq!(bottom_cells[0].border_reserve.top, Twip(10));
        assert_eq!(bottom_cells[0].border_reserve.bottom, Twip(30));

        let reserved = top_cells[0].border_reserve.total().raw()
            + bottom_cells[0].border_reserve.total().raw();
        assert_eq!(reserved, 60, "20 outer top + 10 shared + 30 outer bottom");

        let content = top_cells[0].content_height().raw()
            + top_cells[0].margins.top.raw()
            + top_cells[0].margins.bottom.raw();
        assert_eq!(
            top_cells[0].occupied_height().raw(),
            content + 20,
            "the row must be as tall as its content plus its own top border"
        );
        assert!(
            top_height.raw() >= content + 20 && bottom_height.raw() >= content + 40,
            "resolved row heights carry the reserve: {top_height:?} / {bottom_height:?}"
        );

        assert_eq!(
            bottom_cells[0].content_y_offset(*bottom_height).raw(),
            10 + bottom_cells[0].margins.top.raw(),
            "content clears the 10-twip insideH border above it"
        );
    }

    #[test]
    fn a_cells_vertical_borders_come_off_its_content_width() {
        let edge = |sz: i32| ResolvedEdge {
            color: [0, 0, 0, 255],
            width: Twip(sz),
            pattern: BorderPattern::Solid,
        };

        let both = CellBorderReserve::resolve(
            &CellBorders {
                start: Some(edge(120)),
                end: Some(edge(120)),
                ..CellBorders::default()
            },
            false,
        );
        assert_eq!((both.start, both.end), (Twip(60), Twip(60)));
        assert_eq!(both.horizontal(), Twip(120));

        let leading = CellBorderReserve::resolve(
            &CellBorders {
                start: Some(edge(120)),
                ..CellBorders::default()
            },
            false,
        );
        assert_eq!((leading.start, leading.end), (Twip(60), Twip::ZERO));
        assert_eq!(leading.horizontal(), Twip(60));

        let double = CellBorderReserve::resolve(
            &CellBorders {
                start: Some(ResolvedEdge {
                    color: [0, 0, 0, 255],
                    width: Twip(20),
                    pattern: BorderPattern::Double,
                }),
                ..CellBorders::default()
            },
            false,
        );
        assert_eq!(double.start, Twip(30), "half of 3 x 20");

        let horizontal = CellBorderReserve::resolve(
            &CellBorders {
                top: Some(edge(120)),
                bottom: Some(edge(120)),
                ..CellBorders::default()
            },
            true,
        );
        assert_eq!((horizontal.top, horizontal.bottom), (Twip(120), Twip(120)));
        assert_eq!(horizontal.total(), Twip(240));
        assert_eq!(
            horizontal.horizontal(),
            Twip::ZERO,
            "a top/bottom border takes no horizontal space"
        );
        assert_eq!(
            both.total(),
            Twip::ZERO,
            "…and a left/right border takes no vertical space"
        );
    }

    #[test]
    fn a_bordered_cell_flows_at_the_narrower_width() {
        fn run_origin(sz: Option<u32>) -> (Twip, Twip) {
            let black = RgbColor { r: 0, g: 0, b: 0 };
            let borders = sz.map_or_else(TableBorders::default, |sz| TableBorders {
                start: Some(colored_edge("single", sz, black)),
                end: Some(colored_edge("single", sz, black)),
                ..TableBorders::default()
            });
            let right_aligned = ParagraphProperties {
                alignment: Some(Alignment::End),
                ..ParagraphProperties::default()
            };
            let table = Table {
                id: node(70),
                grid: vec![GridColumn {
                    width_twips: Some(4000),
                }],
                grid_change: None,
                properties: TableProperties {
                    borders,
                    ..TableProperties::default()
                },
                rows: vec![ModelRow {
                    id: node(71),
                    properties: TableRowProperties::default(),
                    cells: vec![TableCell {
                        id: node(80),
                        properties: TableCellProperties::default(),
                        blocks: vec![BlockNode::Paragraph(Paragraph {
                            id: node(81),
                            properties: right_aligned.into(),
                            inlines: vec![run_node(82, "R", RunProperties::default())],
                        })],
                    }],
                }],
            };
            let rows = flow_table_rows(table, Twip(9000));
            let [BlockFragment::TableRow { cells, .. }] = rows.as_slice() else {
                panic!("expected one table row");
            };
            let [BlockFragment::Paragraph { lines, .. }] = cells[0].blocks.as_slice() else {
                panic!("expected one paragraph in the cell");
            };
            let origin = lines.lines[0].runs[0].origin.x;
            (origin, cells[0].border_reserve.horizontal())
        }

        let (plain, plain_reserve) = run_origin(None);
        assert_eq!(plain_reserve, Twip::ZERO, "no borders, no reserve");

        let (narrowed, reserve) = run_origin(Some(48));
        assert_eq!(reserve, Twip(120));
        assert_eq!(
            plain.raw() - narrowed.raw(),
            120,
            "the right-aligned run must start 120 twips further left, which it \
             can only do if the cell flowed at the narrower width: {plain:?} -> \
             {narrowed:?}"
        );
    }

    #[test]
    fn a_double_edge_reserves_three_times_its_authored_width() {
        let edge = |pattern| ResolvedEdge {
            color: [0, 0, 0, 255],
            width: Twip(20),
            pattern,
        };
        assert_eq!(edge(BorderPattern::Double).total_thickness(), Twip(60));
        for pattern in [
            BorderPattern::Solid,
            BorderPattern::Dotted,
            BorderPattern::Dashed,
            BorderPattern::DotDash,
            BorderPattern::DotDotDash,
        ] {
            assert_eq!(
                edge(pattern).total_thickness(),
                Twip(20),
                "{pattern:?} occupies exactly its authored width"
            );
        }
    }

    #[test]
    fn horizontal_border_conflicts_compare_abutting_rows() {
        let red = RgbColor { r: 255, g: 0, b: 0 };
        let blue = RgbColor { r: 0, g: 0, b: 255 };
        let upper = text_cell(
            60,
            TableCellProperties {
                borders: TableBorders {
                    bottom: Some(colored_edge("single", 4, red)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            },
            "upper",
        );
        let lower = text_cell(
            61,
            TableCellProperties {
                borders: TableBorders {
                    top: Some(colored_edge("double", 24, blue)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            },
            "lower",
        );
        let table = Table {
            id: node(50),
            grid: vec![GridColumn {
                width_twips: Some(3000),
            }],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![
                ModelRow {
                    id: node(51),
                    properties: TableRowProperties::default(),
                    cells: vec![upper],
                },
                ModelRow {
                    id: node(52),
                    properties: TableRowProperties::default(),
                    cells: vec![lower],
                },
            ],
        };

        let rows = flow_table_rows(table, Twip(9000));
        let [
            BlockFragment::TableRow {
                cells: upper_cells, ..
            },
            BlockFragment::TableRow {
                cells: lower_cells, ..
            },
        ] = rows.as_slice()
        else {
            panic!("expected two table rows");
        };
        let winner = Some(ResolvedEdge {
            color: [0, 0, 255, 255],
            width: Twip(60),
            pattern: BorderPattern::Double,
        });
        assert_eq!(upper_cells[0].borders.bottom, winner);
        assert_eq!(lower_cells[0].borders.top, winner);
    }

    #[test]
    fn horizontal_conflicts_find_every_cell_overlapping_a_grid_span() {
        let spanning = text_cell(
            60,
            TableCellProperties {
                grid_span: Some(2),
                borders: TableBorders {
                    bottom: Some(edge("single", 4)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            },
            "span",
        );
        let lower_left = text_cell(
            61,
            TableCellProperties {
                borders: TableBorders {
                    top: Some(edge("double", 24)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            },
            "left",
        );
        let lower_right = text_cell(
            62,
            TableCellProperties {
                borders: TableBorders {
                    top: Some(edge("single", 8)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            },
            "right",
        );
        let table = Table {
            id: node(50),
            grid: vec![
                GridColumn {
                    width_twips: Some(3000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![
                ModelRow {
                    id: node(51),
                    properties: TableRowProperties::default(),
                    cells: vec![spanning],
                },
                ModelRow {
                    id: node(52),
                    properties: TableRowProperties::default(),
                    cells: vec![lower_left, lower_right],
                },
            ],
        };

        let rows = flow_table_rows(table, Twip(9000));
        let [
            BlockFragment::TableRow {
                cells: upper_cells, ..
            },
            BlockFragment::TableRow {
                cells: lower_cells, ..
            },
        ] = rows.as_slice()
        else {
            panic!("expected two table rows");
        };
        assert_eq!(
            upper_cells[0].borders.bottom.map(|border| border.width),
            Some(Twip(60)),
            "the spanning edge inspects both abutting lower cells"
        );
        assert_eq!(
            upper_cells[0].borders.bottom_segments,
            vec![
                ResolvedBorderSegment {
                    offset: Twip(0),
                    length: Twip(3000),
                    edge: ResolvedEdge {
                        color: [0, 0, 0, 255],
                        width: Twip(60),
                        pattern: BorderPattern::Double,
                    },
                },
                ResolvedBorderSegment {
                    offset: Twip(3000),
                    length: Twip(3000),
                    edge: ResolvedEdge {
                        color: [0, 0, 0, 255],
                        width: Twip(20),
                        pattern: BorderPattern::Solid,
                    },
                },
            ],
            "each differently styled abutting half keeps its own conflict winner"
        );
        assert_eq!(
            lower_cells[0].borders.top.map(|border| border.width),
            Some(Twip(60))
        );
        assert_eq!(
            lower_cells[1].borders.top.map(|border| border.width),
            Some(Twip(20))
        );
    }

    #[test]
    fn equal_horizontal_segment_winners_are_coalesced() {
        let spanning = text_cell(
            60,
            TableCellProperties {
                grid_span: Some(2),
                borders: TableBorders {
                    bottom: Some(edge("single", 4)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            },
            "span",
        );
        let same_top = || TableCellProperties {
            borders: TableBorders {
                top: Some(edge("dashed", 8)),
                ..TableBorders::default()
            },
            ..TableCellProperties::default()
        };
        let table = Table {
            id: node(50),
            grid: vec![
                GridColumn {
                    width_twips: Some(3000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![
                ModelRow {
                    id: node(51),
                    properties: TableRowProperties::default(),
                    cells: vec![spanning],
                },
                ModelRow {
                    id: node(52),
                    properties: TableRowProperties::default(),
                    cells: vec![
                        text_cell(61, same_top(), "left"),
                        text_cell(62, same_top(), "right"),
                    ],
                },
            ],
        };
        let rows = flow_table_rows(table, Twip(9000));
        let BlockFragment::TableRow { cells, .. } = &rows[0] else {
            panic!("expected a row")
        };
        assert_eq!(
            cells[0].borders.bottom_segments,
            vec![ResolvedBorderSegment {
                offset: Twip(0),
                length: Twip(6000),
                edge: ResolvedEdge {
                    color: [0, 0, 0, 255],
                    width: Twip(20),
                    pattern: BorderPattern::Dashed,
                },
            }]
        );
    }

    #[test]
    fn a_nil_cell_border_suppresses_the_abutting_visible_border() {
        let left = text_cell(
            60,
            TableCellProperties {
                borders: TableBorders {
                    end: Some(edge("single", 8)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            },
            "left",
        );
        let right = text_cell(
            61,
            TableCellProperties {
                borders: TableBorders {
                    start: Some(edge("nil", 0)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            },
            "right",
        );
        let table = Table {
            id: node(50),
            grid: vec![
                GridColumn {
                    width_twips: Some(3000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![ModelRow {
                id: node(51),
                properties: TableRowProperties::default(),
                cells: vec![left, right],
            }],
        };
        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a row");
        };
        assert_eq!(cells[0].borders.end, None);
        assert_eq!(cells[1].borders.start, None);
    }

    #[test]
    fn cell_shading_overrides_the_table_shading_fallback() {
        let table_fill = RgbColor {
            r: 240,
            g: 230,
            b: 220,
        };
        let cell_fill = RgbColor {
            r: 10,
            g: 20,
            b: 30,
        };
        let table = Table {
            id: node(50),
            grid: vec![
                GridColumn {
                    width_twips: Some(3000),
                },
                GridColumn {
                    width_twips: Some(3000),
                },
            ],
            grid_change: None,
            properties: TableProperties {
                shading: Shading {
                    fill: Some(table_fill),
                    ..Shading::default()
                },
                ..TableProperties::default()
            },
            rows: vec![ModelRow {
                id: node(51),
                properties: TableRowProperties::default(),
                cells: vec![
                    text_cell(60, TableCellProperties::default(), "table fill"),
                    text_cell(
                        61,
                        TableCellProperties {
                            shading: Shading {
                                fill: Some(cell_fill),
                                ..Shading::default()
                            },
                            ..TableCellProperties::default()
                        },
                        "cell fill",
                    ),
                ],
            }],
        };
        let BlockFragment::TableRow { cells, .. } = flow_single_row(table, Twip(9000)) else {
            panic!("expected a row");
        };
        assert_eq!(cells[0].shading, Some([240, 230, 220, 255]));
        assert_eq!(cells[1].shading, Some([10, 20, 30, 255]));
    }

    #[test]
    fn table_style_and_cnf_style_conditional_shading_differ_from_the_unstyled_default() {
        use crate::docs::model::v1::{
            CnfStyle, Style, StyleKind, TableLook, TableStyleOverride, TableStyleRegion,
        };

        let base_fill = RgbColor {
            r: 220,
            g: 220,
            b: 220,
        };
        let header_fill = RgbColor {
            r: 40,
            g: 70,
            b: 130,
        };
        let sid = StyleId::new(NodeId::from_parts(9, 1).unwrap());
        let table_style = Style {
            kind: StyleKind::Table,
            is_default: false,
            name: None,
            aliases: None,
            based_on: None,
            next: None,
            link: None,
            hidden: false,
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            q_format: false,
            locked: false,
            paragraph: None,
            run: None,
            table: None,
            table_row: None,
            table_cell: Some(TableCellProperties {
                shading: Shading {
                    fill: Some(base_fill),
                    ..Shading::default()
                },
                ..TableCellProperties::default()
            }),
            conditional: vec![TableStyleOverride {
                region: TableStyleRegion::FirstRow,
                paragraph: None,
                run: None,
                table: None,
                table_row: None,
                table_cell: Some(TableCellProperties {
                    shading: Shading {
                        fill: Some(header_fill),
                        ..Shading::default()
                    },
                    ..TableCellProperties::default()
                }),
            }],
            custom_style: false,
        };
        let mut definitions = Definitions::default();
        definitions.styles.insert(sid, table_style);

        let build = |style_ref: Option<StyleId>, look: TableLook| Table {
            id: node(50),
            grid: vec![GridColumn {
                width_twips: Some(3000),
            }],
            grid_change: None,
            properties: TableProperties {
                style_ref,
                look,
                ..TableProperties::default()
            },
            rows: vec![
                ModelRow {
                    id: node(51),
                    properties: TableRowProperties {
                        conditional_format: Some(CnfStyle {
                            first_row: true,
                            ..CnfStyle::default()
                        }),
                        ..TableRowProperties::default()
                    },
                    cells: vec![text_cell(60, TableCellProperties::default(), "header")],
                },
                ModelRow {
                    id: node(52),
                    properties: TableRowProperties::default(),
                    cells: vec![text_cell(62, TableCellProperties::default(), "body")],
                },
            ],
        };

        let styled = build(
            Some(sid),
            TableLook {
                first_row: true,
                ..TableLook::default()
            },
        );
        let shaper = ParleyShaper::new();
        let document = document_with_definitions(
            vec![BlockNode::Table(Box::new(styled))],
            definitions.clone(),
        );
        let galley = build_galley(&document, &shaper, Twip(9000));
        let BlockFragment::TableRow {
            cells: header_row, ..
        } = &galley[0]
        else {
            panic!("expected the header row fragment");
        };
        let BlockFragment::TableRow {
            cells: body_row, ..
        } = &galley[1]
        else {
            panic!("expected the body row fragment");
        };
        assert_eq!(
            header_row[0].shading,
            Some([40, 70, 130, 255]),
            "the first-row conditional region fill applies, not the style base"
        );
        assert_eq!(
            body_row[0].shading,
            Some([220, 220, 220, 255]),
            "a row matching no conditional region still gets the style's base fill"
        );

        let look_disabled = build(Some(sid), TableLook::default());
        let document_disabled =
            document_with_definitions(vec![BlockNode::Table(Box::new(look_disabled))], definitions);
        let galley_disabled = build_galley(&document_disabled, &shaper, Twip(9000));
        let BlockFragment::TableRow {
            cells: header_row_disabled,
            ..
        } = &galley_disabled[0]
        else {
            panic!("expected the header row fragment");
        };
        assert_eq!(
            header_row_disabled[0].shading,
            Some([220, 220, 220, 255]),
            "disabling tblLook.first_row suppresses the conditional region"
        );

        let unstyled = build(None, TableLook::default());
        let BlockFragment::TableRow {
            cells: unstyled_row,
            ..
        } = flow_single_row(unstyled, Twip(9000))
        else {
            panic!("expected a row");
        };
        assert_eq!(
            unstyled_row[0].shading, None,
            "no style_ref means no table-style layer contributes a fill"
        );
    }

    #[test]
    fn conditional_table_style_text_and_borders_drive_measurement_and_final_flow() {
        use crate::docs::model::v1::{
            CnfStyle, Color, Style, StyleKind, TableLook, TableStyleOverride, TableStyleRegion,
        };

        let sid = StyleId::new(NodeId::from_parts(9, 2).unwrap());
        let green = RgbColor {
            r: 20,
            g: 140,
            b: 60,
        };
        let table_style = Style {
            kind: StyleKind::Table,
            is_default: false,
            name: None,
            aliases: None,
            based_on: None,
            next: None,
            link: None,
            hidden: false,
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            q_format: false,
            locked: false,
            paragraph: None,
            run: Some(RunProperties {
                size_half_points: Some(20),
                ..RunProperties::default()
            }),
            table: Some(TableProperties {
                borders: TableBorders {
                    top: Some(colored_edge(
                        "single",
                        8,
                        RgbColor {
                            r: 160,
                            g: 30,
                            b: 30,
                        },
                    )),
                    ..TableBorders::default()
                },
                ..TableProperties::default()
            }),
            table_row: None,
            table_cell: None,
            conditional: vec![TableStyleOverride {
                region: TableStyleRegion::FirstRow,
                paragraph: Some(ParagraphProperties {
                    spacing: Some(Spacing {
                        before_twips: Some(180),
                        after_twips: Some(180),
                        ..Spacing::default()
                    }),
                    ..ParagraphProperties::default()
                }),
                run: Some(RunProperties {
                    bold: Some(true),
                    size_half_points: Some(40),
                    color: Some(Color::Rgb(RgbColor {
                        r: 30,
                        g: 60,
                        b: 120,
                    })),
                    ..RunProperties::default()
                }),
                table: None,
                table_row: None,
                table_cell: Some(TableCellProperties {
                    borders: TableBorders {
                        top: Some(colored_edge("double", 16, green)),
                        ..TableBorders::default()
                    },
                    ..TableCellProperties::default()
                }),
            }],
            custom_style: false,
        };
        let mut definitions = Definitions::default();
        definitions.styles.insert(sid, table_style);
        let build = |style_ref| Table {
            id: node(350),
            grid: Vec::new(),
            grid_change: None,
            properties: TableProperties {
                style_ref,
                look: TableLook {
                    first_row: true,
                    ..TableLook::default()
                },
                ..TableProperties::default()
            },
            rows: vec![
                ModelRow {
                    id: node(351),
                    properties: TableRowProperties {
                        conditional_format: Some(CnfStyle {
                            first_row: true,
                            ..CnfStyle::default()
                        }),
                        ..TableRowProperties::default()
                    },
                    cells: vec![text_cell(
                        352,
                        TableCellProperties::default(),
                        "conditional header metrics",
                    )],
                },
                ModelRow {
                    id: node(353),
                    properties: TableRowProperties::default(),
                    cells: vec![text_cell(
                        354,
                        TableCellProperties::default(),
                        "conditional header metrics",
                    )],
                },
            ],
        };

        let shaper = ParleyShaper::new();
        let styled_doc = document_with_definitions(
            vec![BlockNode::Table(Box::new(build(Some(sid))))],
            definitions.clone(),
        );
        let styled = build_galley(&styled_doc, &shaper, Twip(9000));
        let unstyled_doc =
            document_with_definitions(vec![BlockNode::Table(Box::new(build(None)))], definitions);
        let unstyled = build_galley(&unstyled_doc, &shaper, Twip(9000));

        fn row(fragment: &BlockFragment) -> (&[CellFragment], Twip) {
            match fragment {
                BlockFragment::TableRow { cells, height, .. } => (cells, *height),
                BlockFragment::Paragraph { .. } => panic!("expected table row"),
            }
        }
        fn run(cell: &CellFragment) -> &GlyphRun {
            match &cell.blocks[0] {
                BlockFragment::Paragraph { lines, .. } => &lines.lines[0].runs[0],
                BlockFragment::TableRow { .. } => panic!("expected paragraph"),
            }
        }
        let (header, header_height) = row(&styled[0]);
        let (body, body_height) = row(&styled[1]);
        let (unstyled_header, _) = row(&unstyled[0]);

        assert_eq!(run(&header[0]).size, Twip(400));
        assert_eq!(run(&header[0]).color, [30, 60, 120, 255]);
        assert_eq!(run(&body[0]).size, Twip(200));
        assert!(
            header_height > body_height,
            "conditional pPr spacing grows the header row"
        );
        assert!(
            header[0].width > unstyled_header[0].width,
            "auto-fit measurement uses the conditional 20pt font"
        );
        assert_eq!(header[0].borders.top.unwrap().color, [20, 140, 60, 255]);
        assert_eq!(
            header[0].borders.top.unwrap().pattern,
            BorderPattern::Double
        );
    }

    #[test]
    fn an_unstyled_nested_table_does_not_inherit_the_outer_table_style() {
        use crate::docs::model::v1::{Style, StyleKind};

        let sid = StyleId::new(NodeId::from_parts(9, 3).unwrap());
        let style = Style {
            kind: StyleKind::Table,
            is_default: false,
            name: None,
            aliases: None,
            based_on: None,
            next: None,
            link: None,
            hidden: false,
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            q_format: false,
            locked: false,
            paragraph: None,
            run: Some(RunProperties {
                size_half_points: Some(40),
                ..RunProperties::default()
            }),
            table: None,
            table_row: None,
            table_cell: None,
            conditional: Vec::new(),
            custom_style: false,
        };
        let nested = Table {
            id: node(420),
            grid: vec![GridColumn {
                width_twips: Some(1800),
            }],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![ModelRow {
                id: node(421),
                properties: TableRowProperties::default(),
                cells: vec![text_cell(422, TableCellProperties::default(), "nested")],
            }],
        };
        let outer = Table {
            id: node(410),
            grid: vec![GridColumn {
                width_twips: Some(4000),
            }],
            grid_change: None,
            properties: TableProperties {
                style_ref: Some(sid),
                ..TableProperties::default()
            },
            rows: vec![ModelRow {
                id: node(411),
                properties: TableRowProperties::default(),
                cells: vec![TableCell {
                    id: node(412),
                    properties: TableCellProperties::default(),
                    blocks: vec![
                        paragraph(413, vec![run_node(414, "before", RunProperties::default())]),
                        BlockNode::Table(Box::new(nested)),
                        paragraph(415, vec![run_node(416, "after", RunProperties::default())]),
                    ],
                }],
            }],
        };
        let mut definitions = Definitions::default();
        definitions.styles.insert(sid, style);
        let shaper = ParleyShaper::new();
        let galley = build_galley(
            &document_with_definitions(vec![BlockNode::Table(Box::new(outer))], definitions),
            &shaper,
            Twip(9000),
        );
        let BlockFragment::TableRow { cells, .. } = &galley[0] else {
            panic!("expected outer row");
        };
        let run_size = |block: &BlockFragment| match block {
            BlockFragment::Paragraph { lines, .. } => lines.lines[0].runs[0].size,
            BlockFragment::TableRow { cells, .. } => match &cells[0].blocks[0] {
                BlockFragment::Paragraph { lines, .. } => lines.lines[0].runs[0].size,
                BlockFragment::TableRow { .. } => panic!("expected nested paragraph"),
            },
        };
        assert_eq!(run_size(&cells[0].blocks[0]), Twip(400));
        assert_eq!(run_size(&cells[0].blocks[1]), Twip(220));
        assert_eq!(run_size(&cells[0].blocks[2]), Twip(400));
    }

    #[test]
    fn an_inline_drawing_becomes_an_image_paint_item_with_the_extent_derived_rect() {
        use crate::docs::layout::compose::compose_paragraph;
        use crate::docs::layout::display::PaintItem;
        use crate::docs::model::v1::{Drawing, Extent, MediaId, MediaReference};

        let media_id = MediaId::new(NodeId::from_parts(70, 1).unwrap());
        let mut media = DefinitionMap::default();
        media.insert(
            media_id,
            MediaReference {
                relationship_id: "rId7".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        let definitions = Definitions {
            media,
            ..Definitions::default()
        };
        let para = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(10, 1).unwrap(),
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                run_node(12, "before ", RunProperties::default()),
                InlineNode::Drawing(Box::new(Drawing {
                    hyperlink: None,
                    opacity: None,
                    id: NodeId::from_parts(11, 1).unwrap(),
                    media: media_id,
                    extent: Some(Extent {
                        width_emu: 190_500,
                        height_emu: 127_000,
                    }),
                    descr: None,
                    crop: None,
                    border: None,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                })),
                run_node(13, " after", RunProperties::default()),
            ],
        });
        let doc =
            Document::new(NodeId::from_parts(1, 1).unwrap(), vec![para], definitions).unwrap();

        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!("expected a paragraph fragment");
        };
        let image_line = lines
            .lines
            .iter()
            .find(|line| !line.images.is_empty())
            .expect("an inline image was placed");
        let image = &image_line.images[0];
        assert_eq!(image.media, "word/media/image1.png");
        assert_eq!(
            image.size,
            Size::new(Twip(300), Twip(200)),
            "190500×127000 EMU resolves to 300×200 twips"
        );
        assert!(
            image.origin.x > Twip::ZERO,
            "the image follows the leading text on the same line"
        );
        assert!(
            image_line.runs.iter().any(|run| {
                let right = run.origin.x
                    + run
                        .glyphs
                        .iter()
                        .fold(Twip::ZERO, |advance, glyph| advance + glyph.advance);
                run.origin.x >= image.origin.x + image.size.width
                    || right > image.origin.x + image.size.width
            }),
            "the trailing text continues after the image instead of moving to a standalone line"
        );
        assert!(
            image_line.height >= image.size.height,
            "the image contributes to the shared line box height"
        );

        let list = compose_paragraph(lines, Point::new(Twip::ZERO, Twip::ZERO));
        let rect = list
            .items
            .iter()
            .find_map(|item| match item {
                PaintItem::Image { media, rect, .. } if media == "word/media/image1.png" => {
                    Some(*rect)
                }
                _ => None,
            })
            .expect("an image paint item");
        assert_eq!(
            rect.size,
            Size::new(Twip(300), Twip(200)),
            "the paint rect carries the extent-derived size"
        );
    }

    #[test]
    fn a_tall_inline_image_line_is_at_least_as_tall_as_its_own_ascent_plus_descent() {
        use crate::docs::model::v1::{Drawing, Extent, MediaId, MediaReference};

        let media_id = MediaId::new(NodeId::from_parts(80, 1).unwrap());
        let mut media = DefinitionMap::default();
        media.insert(
            media_id,
            MediaReference {
                relationship_id: "rId8".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/tall.png".to_owned(),
            },
        );
        let definitions = Definitions {
            media,
            ..Definitions::default()
        };
        let para = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(20, 1).unwrap(),
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                run_node(22, "Paragraph with an image: ", RunProperties::default()),
                InlineNode::Drawing(Box::new(Drawing {
                    hyperlink: None,
                    opacity: None,
                    id: NodeId::from_parts(21, 1).unwrap(),
                    extent: Some(Extent {
                        width_emu: 152_400,
                        height_emu: 152_400,
                    }),
                    media: media_id,
                    descr: None,
                    crop: None,
                    border: None,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                })),
            ],
        });
        let doc =
            Document::new(NodeId::from_parts(1, 1).unwrap(), vec![para], definitions).unwrap();

        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!("expected a paragraph fragment");
        };
        let line = lines
            .lines
            .iter()
            .find(|line| !line.images.is_empty())
            .expect("the inline image was placed on a line");

        assert!(
            line.ascent >= Twip(240),
            "the line's ascent grows to hold the 240-twip image (ascent {})",
            line.ascent.raw()
        );
        assert!(
            line.height >= line.ascent + line.descent,
            "a line box shorter than its own ascent + descent means negative half-leading: height {} < ascent {} + descent {}",
            line.height.raw(),
            line.ascent.raw(),
            line.descent.raw()
        );
        assert!(
            line.height >= Twip(240) + line.descent,
            "the line advances by the image plus the text descent (height {})",
            line.height.raw()
        );
        let image = &line.images[0];
        assert!(
            image.origin.y + image.size.height <= line.height,
            "the image's bottom is inside its line box (image bottom {} vs line height {})",
            (image.origin.y + image.size.height).raw(),
            line.height.raw()
        );
        assert!(
            image.origin.y > Twip::ZERO - line.height,
            "the image is still anchored to this line, not an earlier one (origin.y {})",
            image.origin.y.raw()
        );
    }

    #[test]
    fn a_cropped_inline_drawing_carries_its_crop_into_the_image_paint_item() {
        use crate::docs::layout::compose::compose_paragraph;
        use crate::docs::layout::display::PaintItem;
        use crate::docs::model::v1::{CropRect, Drawing, Extent, MediaId, MediaReference};

        let media_id = MediaId::new(NodeId::from_parts(70, 1).unwrap());
        let mut media = DefinitionMap::default();
        media.insert(
            media_id,
            MediaReference {
                relationship_id: "rId7".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        let definitions = Definitions {
            media,
            ..Definitions::default()
        };
        let crop = CropRect {
            left: 10_000,
            top: 20_000,
            right: 5_000,
            bottom: 15_000,
        };
        let drawing = |id: u64, crop: Option<CropRect>| {
            BlockNode::Paragraph(Paragraph {
                id: NodeId::from_parts(id, 1).unwrap(),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Drawing(Box::new(Drawing {
                    hyperlink: None,
                    opacity: None,
                    id: NodeId::from_parts(id + 100, 1).unwrap(),
                    media: media_id,
                    extent: Some(Extent {
                        width_emu: 190_500,
                        height_emu: 127_000,
                    }),
                    descr: None,
                    crop,
                    border: None,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                }))],
            })
        };
        let doc = Document::new(
            NodeId::from_parts(1, 1).unwrap(),
            vec![drawing(10, Some(crop)), drawing(20, None)],
            definitions,
        )
        .unwrap();

        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let paint_crop = |fragment: &BlockFragment| {
            let BlockFragment::Paragraph { lines, .. } = fragment else {
                panic!("expected a paragraph fragment");
            };
            let list = compose_paragraph(lines, Point::new(Twip::ZERO, Twip::ZERO));
            list.items
                .iter()
                .find_map(|item| match item {
                    PaintItem::Image {
                        media, rect, crop, ..
                    } if media == "word/media/image1.png" => Some((*rect, *crop)),
                    _ => None,
                })
                .expect("an image paint item")
        };

        let (cropped_rect, cropped_crop) = paint_crop(&galley[0]);
        let (plain_rect, plain_crop) = paint_crop(&galley[1]);

        assert_eq!(cropped_crop, Some(crop), "the crop reaches the paint item");
        assert_eq!(plain_crop, None, "an uncropped image carries no crop");
        assert_eq!(
            cropped_rect.size,
            Size::new(Twip(300), Twip(200)),
            "cropping does not change the extent-derived display box"
        );
        assert_eq!(cropped_rect.size, plain_rect.size);
    }

    fn text_box_of(fragment: &BlockFragment) -> &InlineTextBox {
        let BlockFragment::Paragraph { lines, .. } = fragment else {
            panic!("expected a paragraph fragment");
        };
        lines
            .lines
            .iter()
            .flat_map(|l| &l.text_boxes)
            .next()
            .expect("a text box was placed inline")
    }

    #[test]
    fn a_text_box_flows_its_paragraph_and_composes_text_inside_a_bordered_box() {
        use crate::docs::layout::compose::compose_paragraph;
        use crate::docs::layout::display::PaintItem;
        use crate::docs::model::v1::{Extent, Fill, Rgba, ShapeStroke, TextBox};

        let text_box = InlineNode::TextBox(Box::new(TextBox {
            hyperlink: None,
            id: NodeId::from_parts(20, 1).unwrap(),
            anchor: None,
            relative_height: None,
            extent: Some(Extent {
                width_emu: 1_270_000,
                height_emu: 635_000,
            }),
            fill: Some(Fill::Solid(Rgba {
                r: 1,
                g: 2,
                b: 3,
                a: 255,
            })),
            border: Some(ShapeStroke {
                color: Rgba {
                    r: 4,
                    g: 5,
                    b: 6,
                    a: 255,
                },
                width_emu: 19_050,
                dash: None,
                head_end: None,
                tail_end: None,
            }),
            body_properties: TextBoxBodyProperties::default(),
            blocks: vec![paragraph(
                21,
                vec![run_node(22, "boxed", RunProperties::default())],
            )],
            shadow: None,
        }));
        let shaper = ParleyShaper::new();
        let galley = build_galley(
            &document(vec![paragraph(10, vec![text_box])]),
            &shaper,
            Twip::from_points(400),
        );

        let tb = text_box_of(&galley[0]);
        assert_eq!(tb.blocks.len(), 1, "the box flowed its one inner paragraph");
        let BlockFragment::Paragraph { lines: inner, .. } = &tb.blocks[0] else {
            panic!("the box's content is a paragraph fragment");
        };
        assert!(
            inner.lines.iter().any(|l| !l.runs.is_empty()),
            "the inner paragraph shaped glyphs"
        );
        assert_eq!(
            tb.size,
            Size::new(Twip(2_000), Twip(1_000)),
            "positive authored dimensions win over flow fallbacks"
        );
        assert_eq!(tb.fill, Some([1, 2, 3, 255]));
        assert_eq!(
            tb.border,
            Some(TextBoxStroke {
                color: [4, 5, 6, 255],
                width: Twip(30),
            })
        );

        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            unreachable!()
        };
        let list = compose_paragraph(lines, Point::new(Twip::ZERO, Twip::ZERO));
        assert!(
            list.items.iter().any(|i| matches!(
                i,
                PaintItem::Rect {
                    stroke: Some(_),
                    ..
                }
            )),
            "the box border paints as a stroked rect"
        );
        assert!(
            list.items
                .iter()
                .any(|i| matches!(i, PaintItem::Glyphs { .. })),
            "the box's text paints inside it"
        );
    }

    #[test]
    fn a_text_box_renders_a_nested_table_through_the_shared_pipeline() {
        use crate::docs::layout::compose::compose_paragraph;
        use crate::docs::layout::display::PaintItem;
        use crate::docs::model::v1::{
            GridColumn, Table, TableCell, TableCellProperties, TableProperties, TableRow,
            TableRowProperties, TextBox,
        };

        let cell = |id: u64, text: &str| TableCell {
            id: NodeId::from_parts(id, 1).unwrap(),
            properties: TableCellProperties::default(),
            blocks: vec![paragraph(
                id + 100,
                vec![run_node(id + 200, text, RunProperties::default())],
            )],
        };
        let table = BlockNode::Table(Box::new(Table {
            id: NodeId::from_parts(50, 1).unwrap(),
            grid: vec![
                GridColumn {
                    width_twips: Some(2000),
                },
                GridColumn {
                    width_twips: Some(2000),
                },
            ],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![TableRow {
                id: NodeId::from_parts(51, 1).unwrap(),
                properties: TableRowProperties::default(),
                cells: vec![cell(60, "a"), cell(61, "b")],
            }],
        }));
        let text_box = InlineNode::TextBox(Box::new(TextBox {
            hyperlink: None,
            id: NodeId::from_parts(20, 1).unwrap(),
            anchor: None,
            relative_height: None,
            extent: None,
            fill: None,
            border: None,
            body_properties: TextBoxBodyProperties::default(),
            blocks: vec![table],
            shadow: None,
        }));
        let shaper = ParleyShaper::new();
        let galley = build_galley(
            &document(vec![paragraph(10, vec![text_box])]),
            &shaper,
            Twip::from_points(400),
        );

        let tb = text_box_of(&galley[0]);
        assert!(
            matches!(tb.blocks[0], BlockFragment::TableRow { .. }),
            "the nested table flowed to a table-row fragment"
        );
        assert_eq!(
            tb.size.width,
            Twip::from_points(400),
            "a missing authored width falls back to the available flow width"
        );
        assert!(
            tb.border.is_none(),
            "layout must not fabricate an outline when the shape has none"
        );

        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            unreachable!()
        };
        let list = compose_paragraph(lines, Point::new(Twip::ZERO, Twip::ZERO));
        let glyph_runs = list
            .items
            .iter()
            .filter(|i| matches!(i, PaintItem::Glyphs { .. }))
            .count();
        assert!(
            glyph_runs >= 2,
            "both nested cells' text paints inside the box"
        );
    }

    #[test]
    fn a_text_box_renders_an_inline_image_through_the_shared_pipeline() {
        use crate::docs::layout::compose::compose_paragraph;
        use crate::docs::layout::display::PaintItem;
        use crate::docs::model::v1::{Drawing, Extent, MediaId, MediaReference, TextBox};

        let media_id = MediaId::new(NodeId::from_parts(70, 1).unwrap());
        let mut media = DefinitionMap::default();
        media.insert(
            media_id,
            MediaReference {
                relationship_id: "rId7".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        let definitions = Definitions {
            media,
            ..Definitions::default()
        };
        let inner_para = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(21, 1).unwrap(),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::Drawing(Box::new(Drawing {
                hyperlink: None,
                opacity: None,
                id: NodeId::from_parts(22, 1).unwrap(),
                media: media_id,
                extent: Some(Extent {
                    width_emu: 190_500,
                    height_emu: 127_000,
                }),
                descr: None,
                crop: None,
                border: None,
                flip_h: false,
                flip_v: false,
                rotation: None,
            }))],
        });
        let para = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(10, 1).unwrap(),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::TextBox(Box::new(TextBox {
                hyperlink: None,
                id: NodeId::from_parts(20, 1).unwrap(),
                anchor: None,
                relative_height: None,
                extent: None,
                fill: None,
                border: None,
                body_properties: TextBoxBodyProperties::default(),
                blocks: vec![inner_para],
                shadow: None,
            }))],
        });
        let doc =
            Document::new(NodeId::from_parts(1, 1).unwrap(), vec![para], definitions).unwrap();
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));

        let tb = text_box_of(&galley[0]);
        let BlockFragment::Paragraph { lines: inner, .. } = &tb.blocks[0] else {
            panic!("the box's content is a paragraph fragment");
        };
        let image = inner
            .lines
            .iter()
            .flat_map(|l| &l.images)
            .next()
            .expect("an inline image was placed inside the box");
        assert_eq!(image.media, "word/media/image1.png");

        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            unreachable!()
        };
        let list = compose_paragraph(lines, Point::new(Twip::ZERO, Twip::ZERO));
        assert!(
            list.items.iter().any(|i| matches!(
                i,
                PaintItem::Image { media, .. } if media == "word/media/image1.png"
            )),
            "the box's image paints inside it"
        );
    }

    #[test]
    fn text_box_body_properties_drive_insets_alignment_autofit_scaling_and_clip() {
        use crate::docs::layout::compose::compose_paragraph;
        use crate::docs::layout::display::PaintItem;
        use crate::docs::model::v1::{
            Extent, TextBox, TextBoxAutoFit, TextBoxBodyProperties, TextBoxHorizontalOverflow,
            TextBoxInsets, TextBoxVerticalAnchor, TextBoxVerticalOverflow,
        };

        let inner = vec![paragraph(
            21,
            vec![run_node(22, "body properties", RunProperties::default())],
        )];
        let fixed = InlineNode::TextBox(Box::new(TextBox {
            hyperlink: None,
            id: NodeId::from_parts(20, 1).unwrap(),
            anchor: None,
            relative_height: None,
            extent: Some(Extent {
                width_emu: 2_000 * 635,
                height_emu: 2_000 * 635,
            }),
            fill: None,
            border: None,
            body_properties: TextBoxBodyProperties {
                insets: TextBoxInsets {
                    left_emu: 200 * 635,
                    top_emu: 100 * 635,
                    right_emu: 300 * 635,
                    bottom_emu: 200 * 635,
                },
                vertical_anchor: TextBoxVerticalAnchor::Center,
                horizontal_overflow: TextBoxHorizontalOverflow::Clip,
                vertical_overflow: TextBoxVerticalOverflow::Clip,
                auto_fit: TextBoxAutoFit::None,
                ..TextBoxBodyProperties::default()
            },
            blocks: inner.clone(),
            shadow: None,
        }));
        let shaper = ParleyShaper::new();
        let galley = build_galley(
            &document(vec![paragraph(10, vec![fixed])]),
            &shaper,
            Twip(4_000),
        );
        let text_box = text_box_of(&galley[0]);
        let content_height = text_box
            .blocks
            .iter()
            .map(BlockFragment::height)
            .fold(Twip::ZERO, |a, h| a + h);
        assert_eq!(text_box.size, Size::new(Twip(2_000), Twip(2_000)));
        assert_eq!(text_box.content_layout.origin.x, Twip(200));
        assert_eq!(
            text_box.content_layout.origin.y,
            Twip(100 + (1_700 - content_height.raw()).max(0) / 2),
            "center anchoring uses the height inside top/bottom insets"
        );
        assert!(text_box.content_layout.clip_horizontal);
        assert!(text_box.content_layout.clip_vertical);
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            unreachable!()
        };
        let list = compose_paragraph(lines, Point::new(Twip::ZERO, Twip::ZERO));
        assert!(list.items.iter().any(|item| matches!(
            item,
            PaintItem::PushClip(rect)
                if rect.origin == Point::new(Twip::ZERO, Twip::ZERO)
                    && rect.size == Size::new(Twip(2_000), Twip(2_000))
        )));
        assert!(
            list.items
                .iter()
                .any(|item| matches!(item, PaintItem::PopClip))
        );

        let base_document = document(vec![paragraph(
            900,
            vec![run_node(901, "host", RunProperties::default())],
        )]);
        let shape_fit = flow_anchored_text_box(
            &base_document,
            &inner,
            &shaper,
            Size::new(Twip(2_000), Twip(1)),
            &TextBoxBodyProperties {
                insets: TextBoxInsets {
                    left_emu: 0,
                    top_emu: 50 * 635,
                    right_emu: 0,
                    bottom_emu: 70 * 635,
                },
                auto_fit: TextBoxAutoFit::Shape,
                ..TextBoxBodyProperties::default()
            },
        );
        let shape_content_height = shape_fit
            .blocks
            .iter()
            .map(BlockFragment::height)
            .fold(Twip::ZERO, |a, h| a + h);
        assert_eq!(
            shape_fit.size.height,
            Twip(shape_content_height.raw() + 120),
            "shape autofit grows the authored height to content plus insets"
        );

        let normal = flow_anchored_text_box(
            &base_document,
            &inner,
            &shaper,
            Size::new(Twip(2_000), Twip(2_000)),
            &TextBoxBodyProperties {
                auto_fit: TextBoxAutoFit::Normal {
                    font_scale: 50_000,
                    line_spacing_reduction: 20_000,
                },
                ..TextBoxBodyProperties::default()
            },
        );
        let BlockFragment::Paragraph { lines, .. } = &normal.blocks[0] else {
            unreachable!()
        };
        let run = lines
            .lines
            .iter()
            .flat_map(|line| &line.runs)
            .next()
            .expect("normal autofit shapes the inner run");
        assert_eq!(run.size, Twip(110));
    }

    #[test]
    fn a_text_box_inside_a_table_cell_uses_the_same_body_properties_path() {
        use crate::docs::model::v1::{
            GridColumn, Table, TableCell, TableCellProperties, TableProperties, TableRow,
            TableRowProperties, TextBox, TextBoxBodyProperties, TextBoxInsets,
            TextBoxVerticalAnchor,
        };

        let text_box = InlineNode::TextBox(Box::new(TextBox {
            hyperlink: None,
            id: NodeId::from_parts(30, 1).unwrap(),
            anchor: None,
            relative_height: None,
            extent: Some(Extent {
                width_emu: 1_000 * 635,
                height_emu: 900 * 635,
            }),
            fill: None,
            border: None,
            body_properties: TextBoxBodyProperties {
                insets: TextBoxInsets {
                    left_emu: 40 * 635,
                    top_emu: 50 * 635,
                    right_emu: 60 * 635,
                    bottom_emu: 70 * 635,
                },
                vertical_anchor: TextBoxVerticalAnchor::Bottom,
                ..TextBoxBodyProperties::default()
            },
            blocks: vec![paragraph(
                31,
                vec![run_node(32, "cell box", RunProperties::default())],
            )],
            shadow: None,
        }));
        let table = BlockNode::Table(Box::new(Table {
            id: NodeId::from_parts(40, 1).unwrap(),
            grid: vec![GridColumn {
                width_twips: Some(2_000),
            }],
            grid_change: None,
            properties: TableProperties::default(),
            rows: vec![TableRow {
                id: NodeId::from_parts(41, 1).unwrap(),
                properties: TableRowProperties::default(),
                cells: vec![TableCell {
                    id: NodeId::from_parts(42, 1).unwrap(),
                    properties: TableCellProperties::default(),
                    blocks: vec![paragraph(43, vec![text_box])],
                }],
            }],
        }));
        let shaper = ParleyShaper::new();
        let galley = build_galley(&document(vec![table]), &shaper, Twip(3_000));
        let BlockFragment::TableRow { cells, .. } = &galley[0] else {
            unreachable!()
        };
        let nested = text_box_of(&cells[0].blocks[0]);
        assert_eq!(nested.content_layout.origin.x, Twip(40));
        assert!(
            nested.content_layout.origin.y.raw() >= 50,
            "bottom anchoring is resolved inside a table cell, not body-only"
        );
    }

    #[test]
    fn conditional_regions_follow_position_and_band_after_the_header_row() {
        use crate::docs::model::v1::TableLook;
        let props = TableProperties {
            look: TableLook {
                first_row: true,
                first_column: true,
                ..TableLook::default()
            },
            row_band_size: Some(2),
            ..TableProperties::default()
        };
        let at = |row, column| {
            positional_cnf(
                &props,
                TablePosition {
                    row,
                    rows: 6,
                    column,
                    columns: 3,
                },
            )
        };
        let header = at(0, 0);
        assert!(header.first_row && header.first_column && header.first_row_first_column);
        assert!(
            !header.odd_h_band && !header.even_h_band,
            "the header row is not banded"
        );
        let bands: Vec<(bool, bool)> = (1..6)
            .map(|row| {
                let cnf = at(row, 1);
                (cnf.odd_h_band, cnf.even_h_band)
            })
            .collect();
        assert_eq!(
            bands,
            vec![
                (true, false),
                (true, false),
                (false, true),
                (false, true),
                (true, false)
            ]
        );
        let last = at(5, 2);
        assert!(last.last_row && last.last_column && last.last_row_last_column);
        assert!(
            !at(2, 0).odd_v_band,
            "an enabled first column is not banded"
        );
        assert!(at(2, 1).odd_v_band && at(2, 2).even_v_band);
    }

    #[test]
    fn cell_margins_resolve_by_precedence() {
        use crate::docs::model::v1::CellMargins;

        let none = resolve_cell_margins(&CellMargins::default(), &CellMargins::default());
        assert_eq!(none.start, Twip(108));
        assert_eq!(none.end, Twip(108));
        assert_eq!(none.top, Twip::ZERO);
        assert_eq!(none.bottom, Twip::ZERO);

        let table = CellMargins {
            top_twips: Some(20),
            start_twips: Some(200),
            bottom_twips: Some(30),
            end_twips: Some(200),
        };
        let from_table = resolve_cell_margins(&CellMargins::default(), &table);
        assert_eq!(from_table.start, Twip(200));
        assert_eq!(from_table.top, Twip(20));

        let cell = CellMargins {
            start_twips: Some(50),
            top_twips: Some(15),
            ..CellMargins::default()
        };
        let effective = resolve_cell_margins(&cell, &table);
        assert_eq!(effective.start, Twip(50), "cell start wins");
        assert_eq!(effective.top, Twip(15), "cell top wins");
        assert_eq!(effective.end, Twip(200), "end falls back to the table");
        assert_eq!(effective.bottom, Twip(30), "bottom falls back to the table");
    }

    #[test]
    fn cell_vertical_alignment_slack_placement() {
        use crate::docs::layout::block::{CellContentMargins, CellFragment, CellVerticalMerge};

        let margins = CellContentMargins {
            top: Twip(10),
            bottom: Twip(10),
            start: Twip(108),
            end: Twip(108),
        };
        let make = |valign: CellVAlign| CellFragment {
            rotation: None,
            id: NodeId::from_parts(9, 1).unwrap(),
            grid_span: 1,
            x: Twip::ZERO,
            width: Twip(3000),
            cell_spacing: Default::default(),
            blocks: vec![BlockFragment::Paragraph {
                id: NodeId::from_parts(10, 1).unwrap(),
                lines: crate::docs::layout::text::LineLayout {
                    lines: vec![crate::docs::layout::text::Line {
                        runs: Vec::new(),
                        ascent: Twip(100),
                        descent: Twip::ZERO,
                        height: Twip(100),
                        clip: false,
                        range: ModelRange::new(
                            ModelPos::new(NodeId::from_parts(10, 1).unwrap(), 0),
                            ModelPos::new(NodeId::from_parts(10, 1).unwrap(), 0),
                        ),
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
                    }],
                },
                box_metrics: BoxMetrics::default(),
                break_control: BreakControl::default(),
                decor: ParagraphDecor::default(),
            }],
            margins,
            vertical_alignment: valign,
            vertical_merge: CellVerticalMerge::None,
            borders: CellBorders::default(),
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading: None,
        };
        let row = Twip(200);
        assert_eq!(
            make(CellVAlign::Top).content_y_offset(row),
            Twip(10),
            "top: just the top margin"
        );
        assert_eq!(
            make(CellVAlign::Center).content_y_offset(row),
            Twip(10 + 40),
            "center: top margin + half the slack"
        );
        assert_eq!(
            make(CellVAlign::Bottom).content_y_offset(row),
            Twip(10 + 80),
            "bottom: top margin + all the slack"
        );
        assert_eq!(make(CellVAlign::Top).occupied_height(), Twip(120));
    }

    fn numbered_document(
        num_fmt: crate::docs::model::v1::NumberFormat,
        lvl_text: &str,
        level_rpr: Option<RunProperties>,
    ) -> Document {
        use crate::docs::model::v1::{
            AbstractNumbering, AbstractNumberingId, NumberingInstance, NumberingInstanceId,
            NumberingLevel, NumberingRef,
        };
        let abs_id = AbstractNumberingId::new(NodeId::from_parts(900, 1).unwrap());
        let inst_id = NumberingInstanceId::new(NodeId::from_parts(901, 1).unwrap());
        let mut definitions = Definitions::default();
        definitions.abstract_numbering.insert(
            abs_id,
            AbstractNumbering {
                levels: vec![NumberingLevel {
                    level: 0,
                    start: 1,
                    num_fmt: Some(num_fmt),
                    lvl_text: Some(lvl_text.to_owned()),
                    lvl_jc: None,
                    suff: Some(crate::docs::model::v1::LevelSuffix::Space),
                    is_lgl: false,
                    paragraph_properties: None,
                    run_properties: level_rpr,
                    style_ref: None,
                    lvl_restart: None,
                    pstyle: None,
                    template_code: None,
                    tentative: false,
                    picture_bullet: None,
                }],
                multi_level_type: None,
                num_style_link: None,
                style_link: None,
            },
        );
        definitions.numbering.insert(
            inst_id,
            NumberingInstance {
                abstract_ref: abs_id,
                overrides: Vec::new(),
            },
        );
        let para = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(10, 1).unwrap(),
            properties: ParagraphProperties {
                numbering: Some(NumberingRef {
                    instance: inst_id,
                    level: 0,
                }),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![run_node(11, "Body", RunProperties::default())],
        });
        Document::new(NodeId::from_parts(1, 1).unwrap(), vec![para], definitions).unwrap()
    }

    #[test]
    fn a_picture_bullet_flows_at_the_hanging_indent_and_composes_as_an_image() {
        use crate::docs::model::v1::{MediaId, MediaReference, PictureBullet};
        let mut doc = numbered_document(crate::docs::model::v1::NumberFormat::Bullet, "•", None);
        let media = MediaId::new(NodeId::from_parts(902, 1).unwrap());
        doc.definitions_mut().media.insert(
            media,
            MediaReference {
                relationship_id: "rIdPictureBullet".into(),
                media_type: "image/png".into(),
                part_name: "word/media/bullet.png".into(),
            },
        );
        let abstract_id = *doc
            .definitions()
            .abstract_numbering
            .iter()
            .next()
            .unwrap()
            .0;
        let level = doc
            .definitions_mut()
            .abstract_numbering
            .get_mut(&abstract_id)
            .unwrap()
            .levels
            .first_mut()
            .unwrap();
        level.picture_bullet = Some(PictureBullet {
            media,
            width: 300,
            height: 600,
        });
        level.suff = Some(LevelSuffix::Tab);
        level.paragraph_properties = Some(ParagraphProperties {
            indentation: Some(Indentation {
                start_twips: Some(720),
                hanging_twips: Some(360),
                ..Indentation::default()
            }),
            tabs: vec![TabStop {
                position_twips: 720,
                alignment: TabAlignment::Start,
                leader: None,
            }],
            ..ParagraphProperties::default()
        });
        let galley = build_galley(&doc, &ParleyShaper::new(), Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!("paragraph");
        };
        let first = &lines.lines[0];
        assert_eq!(first.images.len(), 1);
        assert!(
            !first.runs.iter().any(|run| run.is_marker),
            "picture replaces the fallback glyph"
        );
        let image = &first.images[0];
        assert_eq!(image.media, "word/media/bullet.png");
        assert_eq!(image.origin.x, Twip(-360));
        assert_eq!(image.size, Size::new(Twip(300), Twip(600)));
        assert_eq!(
            image.origin.y + image.size.height,
            first.ascent,
            "picture aligns to baseline"
        );
        assert!(
            first.height >= Twip(600),
            "picture reserves its line height"
        );
        assert_eq!(
            first.runs[0].origin.x,
            Twip::ZERO,
            "suffix tab reaches the body indent"
        );
        let display = crate::docs::layout::compose::compose_paragraph(
            lines,
            Point::new(Twip(1000), Twip(2000)),
        );
        assert!(display.items.iter().any(|item| matches!(item, crate::docs::layout::display::PaintItem::Image { media, rect, .. }
            if media == "word/media/bullet.png" && rect.origin.x == Twip(640) && rect.size.height == Twip(600))));
    }

    #[test]
    fn a_numbered_paragraph_prepends_a_marker_glyph_run_using_the_level_rpr_size() {
        let level_rpr = RunProperties {
            size_half_points: Some(40),
            ..RunProperties::default()
        };
        let doc = numbered_document(
            crate::docs::model::v1::NumberFormat::Decimal,
            "%1.",
            Some(level_rpr),
        );
        let shaper = ParleyShaper::new();
        let galley = build_galley(&doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!("expected a paragraph fragment");
        };
        let first = &lines.lines[0];
        assert!(
            first.runs.iter().any(|r| r.size == Twip(400)),
            "a marker glyph run at the level's 20pt size is present"
        );
        assert!(
            first.runs.iter().any(|r| r.size == Twip(220)),
            "the 11pt body run is also present"
        );
        let marker_x = first
            .runs
            .iter()
            .find(|r| r.size == Twip(400))
            .map(|r| r.origin.x)
            .unwrap();
        let body_x = first
            .runs
            .iter()
            .find(|r| r.size == Twip(220))
            .map(|r| r.origin.x)
            .unwrap();
        assert!(marker_x <= body_x, "the marker precedes the body text");
    }

    #[test]
    fn a_bullet_paragraph_renders_a_marker_and_a_plain_paragraph_does_not() {
        let shaper = ParleyShaper::new();
        let bullet_doc = numbered_document(
            crate::docs::model::v1::NumberFormat::Bullet,
            "\u{2022}",
            None,
        );
        let galley = build_galley(&bullet_doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!("expected a paragraph fragment");
        };
        let bullet_runs = lines.lines[0].runs.len();

        let plain_para = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(10, 1).unwrap(),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run_node(11, "Body", RunProperties::default())],
        });
        let plain_doc = Document::new(
            NodeId::from_parts(1, 1).unwrap(),
            vec![plain_para],
            Definitions::default(),
        )
        .unwrap();
        let plain_galley = build_galley(&plain_doc, &shaper, Twip::from_points(400));
        let BlockFragment::Paragraph { lines: plain, .. } = &plain_galley[0] else {
            panic!("expected a paragraph fragment");
        };
        assert!(
            bullet_runs > plain.lines[0].runs.len(),
            "the bullet item has a marker run the plain paragraph lacks"
        );
    }

    fn hr_node(id: u64, align: HorizontalRuleAlign, width_permille: u16) -> InlineNode {
        InlineNode::HorizontalRule(ModelHorizontalRule {
            id: NodeId::from_parts(id, 1).unwrap(),
            align,
            width_permille,
            thickness_emu: 30 * 635,
            color: Rgba {
                r: 0xA0,
                g: 0xA0,
                b: 0xA0,
                a: 255,
            },
        })
    }

    #[test]
    fn a_full_width_horizontal_rule_paints_a_content_width_line() {
        let shaper = ParleyShaper::new();
        let doc = document(vec![paragraph(
            10,
            vec![hr_node(11, HorizontalRuleAlign::Center, 1000)],
        )]);
        let width = Twip::from_points(400);
        let galley = build_galley(&doc, &shaper, width);
        let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
            panic!("expected a paragraph fragment");
        };
        assert_eq!(lines.lines.len(), 1, "the rule owns a single line");
        let line = &lines.lines[0];
        assert_eq!(line.rules.len(), 1);
        let rule = &line.rules[0];
        assert_eq!(rule.origin.x, Twip::ZERO);
        assert_eq!(rule.size.width, width);
        assert_eq!(rule.size.height, Twip(30));
        assert_eq!(line.height, rule.size.height);
        assert_eq!(rule.color, [0xA0, 0xA0, 0xA0, 255]);
    }

    #[test]
    fn hr_item_positions_a_partial_width_rule_by_alignment() {
        let width = Twip(8000);
        let make = |align| {
            let FlowItem::HorizontalRule(rule) = hr_item(&hr_model(align, 500), width) else {
                panic!("expected a horizontal-rule flow item");
            };
            rule
        };
        let left = make(HorizontalRuleAlign::Left);
        assert_eq!(left.origin.x, Twip::ZERO);
        assert_eq!(left.size.width, Twip(4000));
        let center = make(HorizontalRuleAlign::Center);
        assert_eq!(center.origin.x, Twip(2000));
        let right = make(HorizontalRuleAlign::Right);
        assert_eq!(right.origin.x, Twip(4000));
    }

    #[test]
    fn framed_initial_is_unclipped_and_excludes_following_lines() {
        let drop_cap = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(70, 1).unwrap(),
            properties: ParagraphProperties {
                keep_next: Some(true),
                spacing: Some(Spacing {
                    line_rule: Some(LineRule::Exact),
                    line_twips: Some(700),
                    ..Spacing::default()
                }),
                drop_cap_frame: Some(DropCapFrame {
                    mode: DropCapMode::Drop,
                    lines: 3,
                    wrap: Some(FrameWrap::Around),
                    horizontal_anchor: None,
                    vertical_anchor: None,
                    horizontal_alignment: None,
                    vertical_alignment: None,
                    horizontal_position_twips: None,
                    vertical_position_twips: None,
                    horizontal_space_twips: Some(80),
                    vertical_space_twips: None,
                }),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![run_node(
                71,
                "D",
                RunProperties {
                    size_half_points: Some(117),
                    ..RunProperties::default()
                },
            )],
        });
        let body = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(72, 1).unwrap(),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run_node(
                73,
                &"rop cap body text wraps beside the initial ".repeat(40),
                RunProperties::default(),
            )],
        });
        let document = document(vec![drop_cap, body]);
        let shaper = ParleyShaper::new();
        let width = Twip(5_000);
        let galley = build_galley(&document, &shaper, width);
        let BlockFragment::Paragraph { lines: initial, .. } = &galley[0] else {
            panic!("drop cap paragraph");
        };
        assert_eq!(galley[0].height(), Twip::ZERO);
        assert_eq!(initial.lines.len(), 1);
        assert!(!initial.lines[0].clip, "the large initial is never clipped");
        assert_eq!(initial.lines[0].height, Twip::ZERO);
        assert!(initial.lines[0].runs[0].size >= Twip(1_170));

        let BlockFragment::Paragraph { lines: body, .. } = &galley[1] else {
            panic!("following paragraph");
        };
        let shifted = body
            .lines
            .iter()
            .take_while(|line| {
                line.runs
                    .first()
                    .is_some_and(|run| run.origin.x > Twip::ZERO)
            })
            .count();
        assert!(
            shifted >= 3,
            "the initial occupies at least three body lines"
        );
        assert!(
            body.lines.iter().skip(shifted).any(|line| line
                .runs
                .first()
                .is_some_and(|run| run.origin.x == Twip::ZERO)),
            "the paragraph returns to its full measure below the initial"
        );

        let mut cache = GalleyCache::new();
        assert_eq!(
            build_galley_cached(
                &document,
                &shaper,
                width,
                &mut cache,
                &DirtySet::everything()
            ),
            galley,
            "cached layout uses the coupled drop-cap flow path"
        );
    }

    #[test]
    fn unsupported_frame_wrap_does_not_acquire_drop_cap_layout() {
        let framed = BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(74, 1).unwrap(),
            properties: ParagraphProperties {
                drop_cap_frame: Some(DropCapFrame {
                    mode: DropCapMode::Drop,
                    lines: 3,
                    wrap: Some(FrameWrap::None),
                    horizontal_anchor: None,
                    vertical_anchor: None,
                    horizontal_alignment: None,
                    vertical_alignment: None,
                    horizontal_position_twips: None,
                    vertical_position_twips: None,
                    horizontal_space_twips: None,
                    vertical_space_twips: None,
                }),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![run_node(75, "D", RunProperties::default())],
        });
        let body = paragraph(
            76,
            vec![run_node(77, "ordinary body", RunProperties::default())],
        );
        let galley = build_galley(
            &document(vec![framed, body]),
            &ParleyShaper::new(),
            Twip(5_000),
        );
        assert!(galley[0].height() > Twip::ZERO);
        let BlockFragment::Paragraph { lines, .. } = &galley[1] else {
            panic!("body paragraph");
        };
        assert_eq!(lines.lines[0].runs[0].origin.x, Twip::ZERO);
    }

    #[test]
    fn a_margin_right_square_anchor_becomes_a_local_line_exclusion() {
        use crate::docs::model::v1::{AnchorHorizontal, AnchorVertical, WrapDistances};

        let anchor = DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Margin,
                position: HorizontalPosition::Align(HorizontalAlign::Right),
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Paragraph,
                position: VerticalPosition::Offset(0),
            },
            wrap: WrapMode::Square,
            wrap_text: None,
            wrap_distances: WrapDistances {
                start_emu: 180 * 635,
                ..WrapDistances::default()
            },
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        };
        let items = float_flow_items(
            &anchor,
            &Extent {
                width_emu: 1500 * 635,
                height_emu: 1500 * 635,
            },
            Twip(9_000),
        );
        assert!(
            matches!(
                items.as_slice(),
                [FlowItem::FloatExclusion {
                    side: InlineFloatSide::Right,
                    width: Twip(1680),
                    top: Twip(0),
                    height: Twip(1500),
                }]
            ),
            "supported paragraph-local square wrap"
        );
    }

    fn hr_model(align: HorizontalRuleAlign, width_permille: u16) -> ModelHorizontalRule {
        ModelHorizontalRule {
            id: NodeId::from_parts(11, 1).unwrap(),
            align,
            width_permille,
            thickness_emu: 30 * 635,
            color: Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
        }
    }

    #[test]
    fn a_form_field_paragraph_spans_its_label_text_range() {
        use crate::docs::layout::text::{FieldKind, FieldStyle};

        let node = NodeId::from_parts(7, 1).unwrap();
        let label = StyledRun {
            text: "Name: ".into(),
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
        let field_style = FieldStyle {
            font: FontId(0),
            size: Twip::from_points(11),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            bold: false,
            italic: false,
            letter_spacing: Twip::ZERO,
            decoration: Decoration::default(),
        };
        let items = vec![
            FlowItem::Run(label),
            FlowItem::Field {
                kind: FieldKind::Passthrough,
                value: "     ".to_owned(),
                style: field_style,
                model_len: 5,
            },
        ];
        let range = ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0));
        let shaper = ParleyShaper::new();
        let layout = shape_fielded_paragraph(
            &shaper,
            &items,
            &[],
            Twip(720),
            LineConstraints::default(),
            range,
        );
        assert_eq!(layout.lines.len(), 1);
        let line = &layout.lines[0];
        assert_eq!(line.range.start.offset, 0);
        assert_eq!(
            line.range.end.offset, 11,
            "the line spans the label AND the blank the reader fills in"
        );
        assert_eq!(line.fields.len(), 1);
        let field_run = line.fields[0].run as usize;
        let label_clusters: Vec<u32> = line
            .runs
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != field_run)
            .flat_map(|(_, r)| r.glyphs.iter().map(|g| g.cluster))
            .collect();
        assert_eq!(label_clusters, vec![0, 1, 2, 3, 4, 5]);
        let field_clusters: Vec<u32> = line.runs[field_run]
            .glyphs
            .iter()
            .map(|g| g.cluster)
            .collect();
        assert_eq!(field_clusters, vec![6, 7, 8, 9, 10]);
    }
}
