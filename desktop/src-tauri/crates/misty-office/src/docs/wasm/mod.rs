// SPDX-License-Identifier: Apache-2.0

#[cfg(test)]
use crate::docs::edit::CommonField;
use crate::docs::edit::ParagraphIndex;
use crate::docs::edit::SplitProperties;
use crate::docs::edit::access::Capabilities;
use crate::docs::edit::clone::{CloneReport, clone_block_with_fresh_ids};
use crate::docs::edit::find_shape;
use crate::docs::edit::refused;
use crate::docs::edit::{
    FormatDelta, Operation, Pos, Range as EditRange, RunningRegion, caret_run_properties,
    cell_properties, find_table, locate_cell, locate_table_cell, locate_table_row,
    paragraph_properties, run_properties_in_range,
};
use crate::docs::edit::{find_paragraph_any, surface_block_lists};
use crate::docs::transaction::{Coalesce, Origin, RevisionLog, Transaction, TransactionId};

use crate::docs::edit::{object_descr, text_box_body_properties};
use crate::docs::export::write_document;
use crate::docs::io::PlainTextLimits;
use crate::docs::io::formats;
use crate::docs::io::{
    CompatibilityEntry as IoCompatibilityEntry, CompatibilityReport as IoCompatibilityReport,
    DetectionRequest, DocumentResources, ExportMode, ExportRequest,
    FeatureLocation as IoFeatureLocation, FormatId, FormatSelection,
    ModelOutcome as IoModelOutcome, PdfAdapter, RetentionOutcome as IoRetentionOutcome,
    SourceEnvelope, builtin_registry_with_limits,
};
use crate::docs::layout::block::BlockFragment;
use crate::docs::layout::cascade::{StyleCascade, requested_font_family};
use crate::docs::layout::compose::{ComposeOptions, compose_page_with};
use crate::docs::layout::display::Color as PaintColor;
use crate::docs::layout::document_layout::DEFAULT_TILE_HEIGHT;
use crate::docs::layout::document_layout::LayoutView;
#[cfg(test)]
use crate::docs::layout::document_layout::paginate_document;
use crate::docs::layout::document_layout::paginate_document_after_edit_folded;
use crate::docs::layout::document_layout::{LayoutUpdate, document_page_config};
use crate::docs::layout::flow::{ReviewView, append_node_plain_text, node_plain_text};
use crate::docs::layout::fold::FoldSet;
use crate::docs::layout::font_registry::{EmbeddedFontOutcome, register_embedded_fonts};
use crate::docs::layout::formatting_marks::FormattingMarks;
use crate::docs::layout::hittest::{Direction, HitZone, LayoutSnapshot, RunningBand};
use crate::docs::layout::incremental::{DirtySet, GalleyCache};
use crate::docs::layout::model::{ModelPos, ModelRange};
use crate::docs::layout::page::{AnchorContent, Page, PaginatedLayout};
use crate::docs::layout::paginate::PageConfig;
use crate::docs::layout::reflow_scroll;
use crate::docs::layout::shape::ParleyShaper;
use crate::docs::layout::units::{Point, Rect, Size, Twip};
use crate::docs::layout::windowed::NotWindowable;
use crate::docs::model::v1::BreakKind;
use crate::docs::model::v1::DrawingHyperlink;
use crate::docs::model::v1::EmbeddedKind;
use crate::docs::model::v1::GridColumn;
use crate::docs::model::v1::MediaId;
#[cfg(test)]
use crate::docs::model::v1::NoteId;
use crate::docs::model::v1::NoteKind;
use crate::docs::model::v1::PageBorders;
use crate::docs::model::v1::PageVerticalAlignment;
use crate::docs::model::v1::SectionType;
use crate::docs::model::v1::TableGridMap;
use crate::docs::model::v1::{
    AbstractNumbering, AbstractNumberingId, Alignment, AnchorHorizontal, AnchorVertical, BlockNode,
    BookmarkId, BorderEdge, CellMargins, CellVerticalAlignment, Color, Document, DrawingAnchor,
    Extent, ExternalTarget, FontName, FontRef, GroupTransform, HeightRule, HighlightColor,
    HorizontalAnchor, HorizontalPosition, Hyperlink, HyperlinkTarget, Indentation, InlineNode,
    InternalTarget, LevelSuffix, MAX_EMU, NumberFormat, NumberingInstance, NumberingInstanceId,
    NumberingLevel, NumberingRef, PageMargins, PageOrientation, PageSize as SectionPageSize,
    Paragraph, ParagraphBorders, ParagraphProperties, ReviewProjection, RevisionGroup, RgbColor,
    RowHeight, Run, RunProperties, SectionColumns, SectionId, Spacing, Style, StyleId, StyleKind,
    TabAlignment, TabStop, Table, TableBorders, TableCell, TableCellProperties, TableLayout,
    TableProperties, TableRow, TableWidth, TextBoxAutoFit, TextBoxBodyProperties, UnderlineStyle,
    VerticalAlignment, VerticalAnchor, VerticalMerge, VerticalPosition, WordprocessingGroup,
    WrapMode,
};
use crate::docs::model::v1::{CROP_FULL, CropRect};
#[cfg(test)]
use crate::docs::model::v1::{
    Comment, CommentRangeEnd, CommentRangeStart, CommentReference, MoveKind, Revision,
    RevisionGroupKind, RevisionKind,
};
use crate::docs::model::v1::{DashStyle, LineEnd, LineEndKind};
use crate::docs::model::v1::{DocumentProtection, DocumentProtectionEdit};
use crate::docs::model::v1::{
    DropCapFrame, DropCapMode, FrameHorizontalAlignment, FrameHorizontalAnchor,
    FrameVerticalAlignment, FrameVerticalAnchor, FrameWrap,
};
use crate::docs::model::v1::{Fill, Rgba, ShapeStroke};
use crate::docs::model::v1::{
    FormCheckBox, FormFieldKind, GroupChild, HeaderFooterId, HeaderFooterKind, PointEmu,
    SdtCheckbox, SdtCheckboxSymbol, SdtControlData, Symbol,
};
use crate::docs::model::v1::{LineNumberRestart, LineNumbering};
use crate::docs::model::v1::{Watermark, WatermarkContent, WatermarkLayout, WatermarkPicture};
use crate::docs::model::{IdGenerator, IdSpace, NodeId};
#[cfg(test)]
use crate::docs::ooxml::DocxPackage;
use crate::docs::ooxml::PackageLimits;
use crate::docs::render::{MediaSource, RegistryFontSource, Surface, render};
use crate::docs::review::body::*;
use crate::docs::review::lower as review_lower;
use crate::docs::review::{InsertStyle, Lowered, ReviewIds};
use crate::docs::selection::cell_merge;
use crate::docs::selection::{CellRange, TableCellSelection, cell_grid_start};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::str::FromStr;
use wasm_bindgen::Clamped;
use wasm_bindgen::prelude::*;

mod window;

mod objects;

mod object_align;

mod inline_move;

#[cfg(test)]
#[path = "command_parity_tests.rs"]
mod command_parity_tests;

#[cfg(test)]
#[path = "editing_ux_tests.rs"]
mod editing_ux_tests;

mod save_identity;

#[cfg(test)]
#[path = "identity_tests.rs"]
mod identity_tests;

mod list_levels;
mod story;
use list_levels::set_list_numbering;

mod references;

mod toc;

mod table_tools;

mod picture_insert;

mod shape_points;

mod object_effects;
mod table_layout;

mod clipboard_outline;

mod input_rules;

mod diff;

mod compare_view;

mod quantity;

mod notes_settings;
mod review_display;
mod review_protection;

// Reading a shared snapshot: normalized JSON with its media.
mod snapshot_package;

mod chart;

mod running;

mod accessibility_check;
mod content_controls;
mod form_roles;

mod find_text;

mod print_selection;

mod insert_file;

mod image_text;

use window::BodyLayout;
use window::WindowedBody;

fn viewer_limits() -> PackageLimits {
    PackageLimits {
        max_input_bytes: 200 * 1024 * 1024,
        max_total_expanded_bytes: 512 * 1024 * 1024,
        max_single_expanded_bytes: 200 * 1024 * 1024,
        ..PackageLimits::default()
    }
}

const MAX_VIEWER_BLOCKS: usize = 1_800_000;

const MAX_WHOLE_LAYOUT_BLOCKS: usize = 262_144;

fn viewer_text_limits() -> PlainTextLimits {
    PlainTextLimits {
        max_input_bytes: 200 * 1024 * 1024,
        max_output_bytes: 200 * 1024 * 1024,
        max_paragraphs: MAX_VIEWER_BLOCKS,
        max_unicode_scalar_values: PlainTextLimits::HARD_MAX_UNICODE_SCALAR_VALUES,
        ..PlainTextLimits::default()
    }
}

fn viewer_admission_error(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"{\\rt") {
        return None;
    }
    // One made only of text would otherwise open as plain text.
    if bytes.starts_with(b"%PDF-") {
        return Some("This is a PDF. It can be read, but not opened as a document.".to_owned());
    }
    let lines = bytes.iter().filter(|byte| **byte == b'\n').count() + 1;
    (lines > MAX_VIEWER_BLOCKS).then(|| too_many_blocks(lines))
}

fn too_many_blocks(found: usize) -> String {
    format!(
        "This document has {} paragraphs, more than the {} the browser editor can hold in \
         memory. Split it into smaller documents, or open it in a desktop word processor.",
        thousands(found),
        thousands(MAX_VIEWER_BLOCKS),
    )
}

fn not_windowable_refusal(found: usize, reason: NotWindowable, ceiling: usize) -> String {
    format!(
        "This document has {} paragraphs and {}, so the browser editor has to lay it out whole, \
         and the most it can hold whole is {}. Split it into smaller documents, or open it in a \
         desktop word processor.",
        thousands(found),
        reason.reason(),
        thousands(ceiling),
    )
}

fn windowed_not_available(what: &str) -> String {
    format!(
        "This document is open one page-window at a time because it has more than {} paragraphs, \
         which is the most the browser editor can lay out whole. {what} needs the whole document \
         laid out at once, so it is not available here. Export the document, or split it into \
         smaller ones.",
        thousands(MAX_WHOLE_LAYOUT_BLOCKS),
    )
}

fn thousands(value: usize) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn count_blocks(blocks: &[BlockNode]) -> usize {
    blocks.len()
}

const MAX_HOST_FONT_FACES: usize = 16;
const MAX_HOST_FONT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum EditContext {
    #[default]
    Body,
    Running {
        band: RunningBand,
        page: u32,
    },
}

impl EditContext {
    const fn running_page(self) -> Option<u32> {
        match self {
            Self::Body => None,
            Self::Running { page, .. } => Some(page),
        }
    }
}

#[wasm_bindgen]
pub struct WasmDocument {
    document: Document,
    layout: BodyLayout,
    markup_layout: Option<PaginatedLayout>,
    shaper: ParleyShaper,
    resources: DocumentResources,
    format_state: FormatState,
    default_config: PageConfig,
    edit_context: EditContext,
    edit_ids: IdGenerator,
    log: RevisionLog,
    next_transaction: u128,
    typing_history: Option<TypingHistory>,
    editing_a_form_field: bool,
    form_roles: form_roles::FormRoles,
    capabilities: Capabilities,
    revision_ids: RevisionIdAllocator,
    revision: u32,
    stats: core::cell::RefCell<StatsLedger>,
    galley_cache: GalleyCache,
    saved_styles: BTreeMap<StyleId, Style>,
    bullet_list: Option<NumberingInstanceId>,
    numbered_list: Option<NumberingInstanceId>,
    checklist_unchecked: Option<NumberingInstanceId>,
    checklist_checked: Option<NumberingInstanceId>,
    active_author: Option<ActiveAuthor>,
    layout_view: LayoutView,
    reflow_table_scroll: BTreeMap<NodeId, Twip>,
    paragraph_tracking: Option<Option<String>>,
    marks: FormattingMarks,
    folds: FoldSet,
}

#[derive(Debug)]
struct FormatState {
    source_format: String,
    source: Option<SourceEnvelope>,
    import_report_json: String,
}

impl FormatState {
    #[cfg(test)]
    fn synthetic() -> Self {
        Self {
            source_format: formats::DOCX.to_owned(),
            source: None,
            import_report_json: "{\"entries\":[]}".to_owned(),
        }
    }
}

#[derive(Clone, Debug)]
struct ActiveAuthor {
    name: String,
    initials: String,
    id: Option<String>,
    persist: Option<crate::docs::model::v1::PresenceInfo>,
}

fn derive_initials(name: &str) -> String {
    crate::docs::edit::authorship::derive_initials(name)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct TypingHistory {
    session: u32,
    caret: Pos,
    review_group: Option<RevisionGroup>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HistoryKind {
    Edit,
    Typing,
    Paste,
    Delete,
    Replace,
    ParagraphBreak,
    Formatting,
    LineBreak,
    PageBreak,
    ColumnBreak,
    SectionBreak,
    ParagraphFormatting,
    ListFormatting,
    LinkChange,
    TableResize,
    TableFormatting,
    TableStructure,
    ObjectResize,
    ObjectMove,
    ObjectRotate,
    ObjectFlip,
    ObjectCopy,
    ObjectCrop,
    ObjectAltText,
    ObjectDelete,
    ObjectInsert,
    ImageText,
    ChartInsert,
    DocumentProperties,
    PageSetup,
    StyleChange,
    BookmarkChange,
    FieldChange,
    NoteChange,
    Review,
    ReviewTyping,
    TrackChanges,
    AutoCorrect,
    AutoFormat,
}

impl HistoryKind {
    const fn label(self) -> &'static str {
        match self {
            Self::Edit => "Edit",
            Self::Typing => "Typing",
            Self::Paste => "Paste",
            Self::Delete => "Delete",
            Self::Replace => "Replace",
            Self::ParagraphBreak => "Paragraph break",
            Self::LineBreak => "Line break",
            Self::PageBreak => "Page break",
            Self::ColumnBreak => "Column break",
            Self::SectionBreak => "Section break",
            Self::Formatting => "Formatting",
            Self::ParagraphFormatting => "Paragraph formatting",
            Self::ListFormatting => "List formatting",
            Self::LinkChange => "Link change",
            Self::TableResize => "Table resize",
            Self::TableFormatting => "Table formatting",
            Self::TableStructure => "Table structure",
            Self::ObjectResize => "Object resize",
            Self::ObjectMove => "Object move",
            Self::ObjectRotate => "Rotate object",
            Self::ObjectFlip => "Flip object",
            Self::ObjectCopy => "Copy object",
            Self::ObjectCrop => "Crop",
            Self::ObjectAltText => "Alt text",
            Self::ImageText => "Edit text in picture",
            Self::ObjectDelete => "Delete object",
            Self::ObjectInsert => "Insert image",
            Self::ChartInsert => "Insert chart",
            Self::DocumentProperties => "Document properties",
            Self::PageSetup => "Page setup",
            Self::StyleChange => "Style change",
            Self::BookmarkChange => "Bookmark change",
            Self::FieldChange => "Field change",
            Self::NoteChange => "Note change",
            Self::Review => "Review",
            Self::ReviewTyping => "Review typing",
            Self::TrackChanges => "Track changes",
            Self::AutoCorrect => "AutoCorrect",
            Self::AutoFormat => "AutoFormat",
        }
    }

    fn is_automatic_label(label: &str) -> bool {
        label == Self::AutoCorrect.label() || label == Self::AutoFormat.label()
    }
}

fn history_kind_for_ops(operations: &[Operation]) -> HistoryKind {
    let Some(first) = operations.first() else {
        return HistoryKind::Edit;
    };
    match first {
        Operation::InsertText { .. } => HistoryKind::Typing,
        Operation::DeleteText { .. } => HistoryKind::Delete,
        Operation::SplitParagraph { .. } | Operation::JoinParagraphs { .. } => {
            HistoryKind::ParagraphBreak
        }
        Operation::FormatText { .. }
        | Operation::ClearFormatting { .. }
        | Operation::SetInlines { .. } => HistoryKind::Formatting,
        Operation::SetHyperlink { .. } => HistoryKind::LinkChange,
        Operation::SetParagraphProperties { .. } => HistoryKind::ParagraphFormatting,
        Operation::InsertRow { .. }
        | Operation::DeleteRow { .. }
        | Operation::InsertColumn { .. }
        | Operation::DeleteColumn { .. }
        | Operation::DeleteTable { .. }
        | Operation::InsertTable { .. } => HistoryKind::TableStructure,
        Operation::InsertBlocks { .. } | Operation::DeleteBlocks { .. } => HistoryKind::Paste,
        Operation::SetExtent { .. } | Operation::SetGroupGeometry { .. } => {
            HistoryKind::ObjectResize
        }
        Operation::SetAnchor { .. } => HistoryKind::ObjectMove,
        Operation::SetImageCrop { .. } => HistoryKind::ObjectCrop,
        Operation::SetObjectDescr { .. } => HistoryKind::ObjectAltText,
        Operation::SetTextBoxBody { .. } => HistoryKind::ObjectResize,
        Operation::SetObjectLocks { .. } => HistoryKind::ObjectResize,
        Operation::DeleteObject { .. } | Operation::InsertObjectNode { .. } => {
            HistoryKind::ObjectDelete
        }
        Operation::InsertInlineObject { .. } | Operation::RemoveInlineObject { .. } => {
            HistoryKind::ObjectInsert
        }
        Operation::SetTableCellProperties { .. }
        | Operation::SetTableProperties { .. }
        | Operation::ReplaceTable { .. } => HistoryKind::TableFormatting,
        Operation::SetCoreProperties { .. }
        | Operation::SetDocumentProtection { .. }
        | Operation::SetDefaultTabStop { .. }
        | Operation::RestoreDefaultTabStop { .. }
        | Operation::SetDocumentBackground { .. }
        | Operation::SetMirroredMargins { .. } => HistoryKind::DocumentProperties,
        Operation::UpdateReviewState { .. } => HistoryKind::Review,
        Operation::SetSectionGeometry { .. }
        | Operation::SetSectionLineNumbering { .. }
        | Operation::SetSectionPageBorders { .. }
        | Operation::SetNoteProperties { .. }
        | Operation::SetSectionPageNumbering { .. }
        | Operation::SetSectionVerticalAlignment { .. }
        | Operation::SetSectionWatermark { .. } => HistoryKind::PageSetup,
        Operation::SpliceSectionBoundary { .. } => HistoryKind::SectionBreak,
        Operation::SetStyleDefinition { .. } => HistoryKind::StyleChange,
        Operation::SetAbstractNumbering { .. } | Operation::SetNumberingInstance { .. } => {
            HistoryKind::ListFormatting
        }
        Operation::SetMediaReference { .. } => HistoryKind::Edit,
        Operation::SetChartDefinition { .. } => HistoryKind::ChartInsert,
        Operation::InsertField { .. }
        | Operation::RemoveField { .. }
        | Operation::InsertFieldRange { .. }
        | Operation::RemoveFieldRange { .. } => HistoryKind::FieldChange,
        Operation::CreateBookmark { .. }
        | Operation::DeleteBookmark { .. }
        | Operation::RenameBookmark { .. } => HistoryKind::BookmarkChange,
        Operation::InsertNote { .. } | Operation::RemoveNote { .. } => HistoryKind::NoteChange,
        Operation::CreateHeaderFooterBody { .. }
        | Operation::RemoveHeaderFooterBody { .. }
        | Operation::SetSectionRunningRef { .. }
        | Operation::SetSectionTitlePage { .. }
        | Operation::SetEvenAndOddHeaders { .. } => HistoryKind::Edit,
        Operation::SetTrackRevisions { .. } => HistoryKind::TrackChanges,
        Operation::SetSectionFormProtection { .. } => HistoryKind::SectionBreak,
        Operation::SetShapeFill { .. } | Operation::SetShapeStroke { .. } => {
            HistoryKind::Formatting
        }
    }
}

impl core::fmt::Debug for WasmDocument {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WasmDocument")
            .field("pages", &self.layout.page_count())
            .field("windowed", &self.layout.is_windowed())
            .field("media_parts", &self.document.definitions().media.len())
            .finish_non_exhaustive()
    }
}

#[wasm_bindgen]
pub fn open(bytes: &[u8]) -> Result<WasmDocument, JsValue> {
    open_document(bytes).map_err(to_js)
}

#[wasm_bindgen(js_name = engineVersion)]
#[must_use]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[wasm_bindgen(js_name = openAs)]
pub fn open_as(bytes: &[u8], format_id: &str) -> Result<WasmDocument, JsValue> {
    let format = FormatId::new(format_id)
        .map_err(|error| to_js(format!("invalid format identifier: {error}")))?;
    open_document_as(bytes, FormatSelection::Explicit(format)).map_err(to_js)
}

#[wasm_bindgen]
impl WasmDocument {
    fn current_statistics(&self) -> [Option<i64>; 6] {
        let stats = self.document_stats();
        let pages = self
            .layout
            .page_count_is_exact()
            .then(|| i64::try_from(self.layout.page_count()).unwrap_or(i64::MAX));
        let lines = (!self.layout.is_windowed()).then(|| {
            let lines: usize = self
                .layout
                .resident()
                .pages
                .iter()
                .map(|page| {
                    placed_paragraphs(&page.placed)
                        .iter()
                        .map(|paragraph| paragraph.lines.lines.len())
                        .sum::<usize>()
                })
                .sum();
            i64::try_from(lines).unwrap_or(i64::MAX)
        });
        [
            pages,
            Some(i64::from(stats.words)),
            Some(i64::from(stats.characters)),
            Some(i64::from(stats.characters_with_spaces)),
            lines,
            Some(i64::from(stats.paragraphs)),
        ]
    }

    fn with_current_statistics<T>(
        &mut self,
        statistics: Option<[Option<i64>; 6]>,
        export: impl FnOnce(&Document, &DocumentResources, Option<&SourceEnvelope>) -> T,
    ) -> Option<T> {
        let statistics = statistics?;
        self.document.properties()?;
        let app = &mut self.document.properties_mut().app;
        let slots = [
            &mut app.pages,
            &mut app.words,
            &mut app.characters,
            &mut app.characters_with_spaces,
            &mut app.lines,
            &mut app.paragraphs,
        ];
        let mut previous = [None; 6];
        for ((slot, current), kept) in slots.into_iter().zip(statistics).zip(&mut previous) {
            *kept = *slot;
            if let Some(current) = current {
                *slot = Some(current);
            }
        }
        let result = export(
            &self.document,
            &self.resources,
            self.format_state.source.as_ref(),
        );
        let app = &mut self.document.properties_mut().app;
        for (slot, kept) in [
            &mut app.pages,
            &mut app.words,
            &mut app.characters,
            &mut app.characters_with_spaces,
            &mut app.lines,
            &mut app.paragraphs,
        ]
        .into_iter()
        .zip(previous)
        {
            *slot = kept;
        }
        Some(result)
    }

    fn export_as_inner(
        &mut self,
        format_id: &str,
        mode: &str,
    ) -> Result<WasmExportArtifact, String> {
        let format = FormatId::new(format_id)
            .map_err(|error| format!("invalid format identifier: {error}"))?;
        let mode = match mode {
            "semantic" => ExportMode::Semantic,
            "preserve_when_safe" => ExportMode::PreserveWhenSafe,
            "exact_if_unchanged" => ExportMode::ExactIfUnchanged,
            _ => {
                return Err(
                    "invalid export mode; expected semantic, preserve_when_safe, or exact_if_unchanged"
                        .to_owned(),
                );
            }
        };
        let refresh = format.as_str() == crate::docs::io::formats::DOCX
            && !matches!(mode, ExportMode::ExactIfUnchanged)
            && self.revision != 0;
        let statistics = refresh.then(|| self.current_statistics());
        // PDF is written with this session's shaper, so the faces the host
        // registered are the ones laid out and embedded.
        let artifact = if format.as_str() == formats::PDF {
            let request = ExportRequest {
                document: &self.document,
                resources: &self.resources,
                source: self.format_state.source.as_ref(),
                source_unchanged: self.revision == 0,
                mode,
            };
            PdfAdapter::default()
                .export_with_shaper(request, &self.shaper)
                .map_err(|error| format!("export {format}: {error}"))?
        } else {
            let registry = builtin_registry_with_limits(viewer_limits(), viewer_text_limits());

            let person = if format.as_str() == crate::docs::io::formats::DOCX {
                self.persisted_person()?
            } else {
                None
            };
            let unchanged = self.revision == 0 && person.is_none();
            let export = |document: &Document,
                          resources: &DocumentResources,
                          source: Option<&SourceEnvelope>,
                          source_unchanged: bool| {
                let copy = person
                    .clone()
                    .map(|person| save_identity::with_person(document, person));
                registry.export(
                    &format,
                    ExportRequest {
                        document: copy.as_ref().unwrap_or(document),
                        resources,
                        source,
                        source_unchanged,
                        mode,
                    },
                )
            };
            self.with_current_statistics(statistics, |document, resources, source| {
                export(document, resources, source, false)
            })
            .unwrap_or_else(|| {
                export(
                    &self.document,
                    &self.resources,
                    self.format_state.source.as_ref(),
                    unchanged,
                )
            })
            .map_err(|error| format!("export {format}: {error}"))?
        };
        let report_json = compatibility_report_json(&artifact.report)?;

        Ok(WasmExportArtifact {
            bytes: artifact.bytes,
            format: artifact.format.format.as_str().to_owned(),
            version: artifact.format.version,
            mime_type: artifact.mime_type,
            suggested_extension: artifact.suggested_extension,
            report_json,
        })
    }

    #[wasm_bindgen(getter, js_name = pageCount)]
    #[must_use]
    pub fn page_count(&self) -> u32 {
        let pages = match self.markup_layout.as_ref() {
            Some(markup) => markup.page_count(),
            None => self.layout.page_count(),
        };
        u32::try_from(pages).unwrap_or(u32::MAX)
    }

    #[wasm_bindgen(getter, js_name = pageCountIsExact)]
    #[must_use]
    pub fn page_count_is_exact(&self) -> bool {
        self.markup_layout.is_some() || self.layout.page_count_is_exact()
    }

    #[wasm_bindgen(getter, js_name = estimatedPageCount)]
    #[must_use]
    pub fn estimated_page_count(&self) -> u32 {
        let pages = match self.markup_layout.as_ref() {
            Some(markup) => markup.page_count(),
            None => self.layout.estimated_page_count(),
        };
        u32::try_from(pages).unwrap_or(u32::MAX)
    }

    #[wasm_bindgen(js_name = extendMeasures)]
    pub fn extend_measures(&mut self, blocks: usize) -> bool {
        self.layout.extend(&self.document, &self.shaper, blocks)
    }

    #[wasm_bindgen(js_name = setShowChanges)]
    pub fn set_show_changes(&mut self, on: bool) -> Result<(), JsValue> {
        self.set_show_changes_inner(on).map_err(to_js)
    }

    #[wasm_bindgen(getter, js_name = showingChanges)]
    #[must_use]
    pub fn showing_changes(&self) -> bool {
        self.markup_layout.is_some()
    }

    #[wasm_bindgen(js_name = setFormattingMarks)]
    pub fn set_formatting_marks(&mut self, patch: &str) -> Result<String, JsValue> {
        self.set_formatting_marks_inner(patch).map_err(to_js)
    }

    #[wasm_bindgen(getter, js_name = formattingMarks)]
    #[must_use]
    pub fn formatting_marks(&self) -> String {
        formatting_marks_json(self.marks)
    }

    #[wasm_bindgen(js_name = setLayoutView)]
    pub fn set_layout_view(
        &mut self,
        content_width_twip: i32,
        tile_height_twip: i32,
        gutter_twip: i32,
    ) -> Result<String, JsValue> {
        self.set_layout_view_inner(content_width_twip, tile_height_twip, gutter_twip)
            .map_err(to_js)
    }

    #[wasm_bindgen(getter, js_name = layoutView)]
    #[must_use]
    pub fn layout_view(&self) -> String {
        let (width, height, gutter) = match self.layout_view {
            LayoutView::Paged => (None, None, None),
            LayoutView::Reflow {
                content_width,
                tile_height,
                gutter,
            } => (
                Some(content_width.raw()),
                Some(tile_height.raw()),
                Some(gutter.raw()),
            ),
        };
        serde_json::to_string(&LayoutViewJson {
            reflow: self.layout_view.is_reflow(),
            content_width_twip: width,
            tile_height_twip: height,
            gutter_twip: gutter,
            approximations: self.layout_view.approximations(&self.document),
        })
        .unwrap_or_else(|_| "{\"reflow\":false,\"approximations\":[]}".to_owned())
    }

    #[wasm_bindgen(js_name = reflowTableOverflows)]
    #[must_use]
    pub fn reflow_table_overflows(&self, index: u32) -> String {
        if !self.layout_view.is_reflow() {
            return "[]".to_owned();
        }
        let rows: Vec<TableOverflowJson> =
            reflow_scroll::table_overflows(self.painted_layout(), index as usize)
                .into_iter()
                .map(|overflow| TableOverflowJson {
                    table: overflow.table.to_string(),
                    top_twip: overflow.top.raw(),
                    height_twip: overflow.height.raw(),
                    scroll_width_twip: overflow.scroll_width.raw(),
                    viewport_twip: overflow.viewport.raw(),
                    offset_twip: overflow.offset.raw(),
                })
                .collect();
        serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_owned())
    }

    #[wasm_bindgen(js_name = setReflowTableScroll)]
    pub fn set_reflow_table_scroll(&mut self, index: u32, table: &str, offset_twip: i32) -> i32 {
        self.set_reflow_table_scroll_inner(index as usize, table, offset_twip)
            .map_or(-1, Twip::raw)
    }

    #[wasm_bindgen(js_name = renderReflowTableStrip)]
    pub fn render_reflow_table_strip(
        &mut self,
        index: u32,
        table: &str,
        dpi: f32,
    ) -> Result<PageBitmap, JsValue> {
        self.render_reflow_table_strip_inner(index, table, dpi)
            .map_err(to_js)
    }

    #[wasm_bindgen(getter, js_name = editingUnavailableReason)]
    #[must_use]
    pub fn editing_unavailable_reason(&self) -> String {
        if self.layout.is_windowed() {
            windowed_not_available("Editing")
        } else {
            String::new()
        }
    }

    #[wasm_bindgen(getter, js_name = canUndo)]
    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.log.undo_target().is_some()
    }

    #[wasm_bindgen(getter, js_name = canRedo)]
    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.log.redo_target().is_some()
    }

    #[wasm_bindgen(getter, js_name = undoLabel)]
    #[must_use]
    pub fn undo_label(&self) -> String {
        self.log
            .undo_target()
            .and_then(|group| self.log.label_of(group))
            .unwrap_or_default()
            .to_owned()
    }

    #[wasm_bindgen(getter, js_name = redoLabel)]
    #[must_use]
    pub fn redo_label(&self) -> String {
        self.log
            .redo_target()
            .and_then(|group| self.log.label_of(group))
            .unwrap_or_default()
            .to_owned()
    }

    #[wasm_bindgen(js_name = pageSize)]
    pub fn page_size(&self, index: u32) -> Result<PageSize, JsValue> {
        self.page_size_inner(index).map_err(to_js)
    }

    #[wasm_bindgen(js_name = renderPage)]
    pub fn render_page(&mut self, index: u32, dpi: f32) -> Result<PageBitmap, JsValue> {
        self.render_page_inner(index, dpi).map_err(to_js)
    }

    #[wasm_bindgen(js_name = missingCoverage)]
    #[must_use]
    pub fn missing_coverage(&self) -> Vec<u32> {
        self.shaper
            .registry()
            .missing_coverage()
            .into_iter()
            .map(|c| c as u32)
            .collect()
    }

    #[wasm_bindgen(js_name = registerFallbackFont)]
    pub fn register_fallback_font(&mut self, bytes: &[u8], scripts: Vec<String>) {
        let refs: Vec<&str> = scripts.iter().map(String::as_str).collect();
        self.shaper.register_fallback_font(bytes.to_vec(), &refs);
        self.repaginate();
    }

    #[wasm_bindgen(js_name = registerFonts)]
    pub fn register_fonts(&mut self, bytes: &[u8], lengths: Vec<u32>) -> Result<(), JsValue> {
        self.register_fonts_inner(bytes, &lengths).map_err(to_js)
    }

    #[wasm_bindgen(js_name = hitTest)]
    #[must_use]
    pub fn hit_test(&self, page: u32, x_twip: i32, y_twip: i32) -> Option<HitPayload> {
        let snapshot = LayoutSnapshot::new(self.painted_layout());
        let hit = snapshot.hit_test(page, Point::new(Twip(x_twip), Twip(y_twip)))?;
        let pos = self.edit_pos(hit.pos);
        Some(HitPayload {
            node: pos.node.to_string(),
            offset: pos.offset,
            zone: match hit.zone {
                HitZone::Content => "content",
                HitZone::Outside => "outside",
            },
        })
    }

    #[wasm_bindgen(js_name = linkAt)]
    #[must_use]
    pub fn link_at(&self, page: u32, x_twip: i32, y_twip: i32) -> Option<LinkHit> {
        let point = Point::new(Twip(x_twip), Twip(y_twip));
        let snapshot = LayoutSnapshot::new(self.painted_layout());
        if let Some(hit) = self.drawing_link_at(page, point, &snapshot) {
            return Some(hit);
        }
        let hit = snapshot.hit_test(page, point)?;
        if hit.zone != HitZone::Content {
            return None;
        }
        let paragraph = find_paragraph_any(&self.document, hit.pos.node)?;
        let links = paragraph_links(&NoteAnchorLengths::of(&self.document), paragraph);
        let link = links.into_iter().find(|candidate| {
            let range = ModelRange::new(
                self.view_pos(candidate.range.start),
                self.view_pos(candidate.range.end),
            );
            snapshot
                .selection_rects(range)
                .into_iter()
                .any(|(candidate_page, rect)| candidate_page == page && rect.contains(point))
        })?;

        let (kind, url, anchor, target) = match &link.link.target {
            HyperlinkTarget::External(external) => {
                ("external", external.url.clone(), String::new(), None)
            }
            HyperlinkTarget::Internal(internal) => (
                "internal",
                String::new(),
                internal.anchor.clone(),
                resolve_bookmark(&self.document, &internal.anchor),
            ),
        };
        let (target_node, target_offset, target_page) = target.map_or_else(
            || (String::new(), 0, 0),
            |pos| {
                let target_page = snapshot
                    .caret_rect(self.view_pos(pos))
                    .map_or(0, |(page, _)| page);
                (pos.node.to_string(), pos.offset, target_page)
            },
        );
        Some(LinkHit {
            kind,
            url,
            anchor,
            tooltip: link.link.tooltip.clone().unwrap_or_default(),
            start_node: link.range.start.node.to_string(),
            start_offset: link.range.start.offset,
            end_node: link.range.end.node.to_string(),
            end_offset: link.range.end.offset,
            target_node,
            target_offset,
            target_page,
        })
    }

    fn drawing_link_at(
        &self,
        page: u32,
        point: Point,
        snapshot: &LayoutSnapshot<'_>,
    ) -> Option<LinkHit> {
        let mut under: Vec<_> = self
            .object_boxes_including_group_children()
            .into_iter()
            .filter(|obj| obj.page == page && obj.rect.contains(point))
            .collect();
        under.reverse();
        let node = under.iter().find_map(|obj| {
            drawing_hyperlink_of(&self.document, obj.root)
                .map(|_| obj.root)
                .or_else(|| drawing_hyperlink_of(&self.document, obj.subject).map(|_| obj.subject))
        })?;
        let (link, paragraph) = drawing_hyperlink_with_paragraph(&self.document, node)?;
        let (kind, url, anchor, target) = match &link.target {
            HyperlinkTarget::External(external) => {
                ("external", external.url.clone(), String::new(), None)
            }
            HyperlinkTarget::Internal(internal) => (
                "internal",
                String::new(),
                internal.anchor.clone(),
                resolve_bookmark(&self.document, &internal.anchor),
            ),
        };
        let (target_node, target_offset, target_page) = target.map_or_else(
            || (String::new(), 0, 0),
            |pos| {
                let target_page = snapshot
                    .caret_rect(self.view_pos(pos))
                    .map_or(0, |(page, _)| page);
                (pos.node.to_string(), pos.offset, target_page)
            },
        );
        let id = paragraph.to_string();
        Some(LinkHit {
            kind,
            url,
            anchor,
            tooltip: link.tooltip.clone().unwrap_or_default(),
            start_node: id.clone(),
            start_offset: 0,
            end_node: id,
            end_offset: 0,
            target_node,
            target_offset,
            target_page,
        })
    }

    #[wasm_bindgen(js_name = textBoxHitTest)]
    #[must_use]
    pub fn text_box_hit_test(&self, page: u32, x_twip: i32, y_twip: i32) -> Option<HitPayload> {
        let snapshot = self.painted_snapshot();
        let hit = snapshot.hit_test_text_box(page, Point::new(Twip(x_twip), Twip(y_twip)))?;
        let pos = self.edit_pos(hit.pos);
        Some(HitPayload {
            node: pos.node.to_string(),
            offset: pos.offset,
            zone: match hit.zone {
                HitZone::Content => "content",
                HitZone::Outside => "outside",
            },
        })
    }

    #[wasm_bindgen(js_name = textBoxCaret)]
    #[must_use]
    pub fn text_box_caret(&self, node: &str) -> Option<HitPayload> {
        let node = NodeId::from_str(node).ok()?;
        let pos = surface_block_lists(&self.document)
            .into_iter()
            .find_map(|blocks| first_pos_of_text_box(blocks, node))?;
        Some(HitPayload {
            node: pos.node.to_string(),
            offset: pos.offset,
            zone: "content",
        })
    }

    #[wasm_bindgen(js_name = setEditContext)]
    pub fn set_edit_context(&mut self, band: Option<String>, page: Option<u32>) {
        self.edit_context = match (band.as_deref(), page) {
            (Some("header"), Some(page)) => EditContext::Running {
                band: RunningBand::Header,
                page,
            },
            (Some("footer"), Some(page)) => EditContext::Running {
                band: RunningBand::Footer,
                page,
            },
            _ => EditContext::Body,
        };
    }

    #[wasm_bindgen(js_name = bandAt)]
    #[must_use]
    pub fn band_at(&self, page: u32, x_twip: i32, y_twip: i32) -> String {
        self.painted_snapshot()
            .band_at(page, Point::new(Twip(x_twip), Twip(y_twip)))
            .map(band_name)
            .unwrap_or_default()
            .to_owned()
    }

    #[wasm_bindgen(js_name = resolveClick)]
    #[must_use]
    pub fn resolve_click(&self, page: u32, x_twip: i32, y_twip: i32) -> Option<RunningHitPayload> {
        let point = Point::new(Twip(x_twip), Twip(y_twip));
        let snapshot = self.painted_snapshot();
        let band = snapshot.band_at(page, point);
        match (self.edit_context, band) {
            (EditContext::Running { .. }, Some(band)) => {
                let pos = snapshot.nearest_in_band(page, point, band);
                Some(RunningHitPayload {
                    node: pos.map(|pos| pos.node.to_string()).unwrap_or_default(),
                    offset: pos.map_or(0, |pos| pos.offset),
                    band: band_name(band).to_owned(),
                })
            }
            (EditContext::Running { .. }, None) => self.body_hit(page, point),
            (EditContext::Body, _) => self.body_hit(page, point),
        }
    }

    fn body_hit(&self, page: u32, point: Point) -> Option<RunningHitPayload> {
        let hit = LayoutSnapshot::new(self.painted_layout()).hit_test(page, point)?;
        let pos = self.edit_pos(hit.pos);
        Some(RunningHitPayload {
            node: pos.node.to_string(),
            offset: pos.offset,
            band: String::new(),
        })
    }

    #[wasm_bindgen(js_name = runningHitTest)]
    #[must_use]
    pub fn running_hit_test(
        &self,
        page: u32,
        x_twip: i32,
        y_twip: i32,
    ) -> Option<RunningHitPayload> {
        let snapshot = self.painted_snapshot();
        let hit = snapshot.hit_test_running(page, Point::new(Twip(x_twip), Twip(y_twip)))?;
        let pos = self.edit_pos(hit.pos);
        Some(RunningHitPayload {
            node: pos.node.to_string(),
            offset: pos.offset,
            band: match hit.band {
                RunningBand::Header => "header",
                RunningBand::Footer => "footer",
            }
            .to_owned(),
        })
    }

    #[wasm_bindgen(js_name = runningContentCaret)]
    #[must_use]
    pub fn running_content_caret(&self, region: &str, page: u32) -> Option<HitPayload> {
        let pos = first_pos_of_blocks(self.running_blocks_of(running_region(region)?, page)?)?;
        Some(HitPayload {
            node: pos.node.to_string(),
            offset: pos.offset,
            zone: "content",
        })
    }

    fn running_blocks_of(&self, region: RunningRegion, page: u32) -> Option<&[BlockNode]> {
        let (index, _) = self.running_section(page)?;
        let kind = self.running_kind_for_page(page, index);
        let reference = self.effective_running_ref(index, region, kind)?;
        let definitions = self.document.definitions();
        let body = match region {
            RunningRegion::Header => definitions.headers.get(&reference),
            RunningRegion::Footer => definitions.footers.get(&reference),
        }?;
        Some(&body.blocks)
    }

    fn running_section(&self, page: u32) -> Option<(usize, SectionId)> {
        let sections = &self.document.definitions().sections;
        let index = self
            .page_by_number(page)
            .map(|candidate| candidate.section)
            .and_then(|owner| sections.iter().position(|section| section.id == owner))
            .unwrap_or(0);
        Some((index, sections.get(index)?.id))
    }

    fn page_by_number(&self, page: u32) -> Option<&crate::docs::layout::page::Page> {
        let pages = &self.painted_layout().pages;
        let index = usize::try_from(page.saturating_sub(1)).ok()?;
        pages
            .get(index)
            .filter(|candidate| candidate.number == page)
            .or_else(|| pages.iter().find(|candidate| candidate.number == page))
    }

    fn running_kind_for_page(&self, page: u32, section_index: usize) -> HeaderFooterKind {
        let definitions = self.document.definitions();
        let Some(section) = definitions.sections.get(section_index) else {
            return HeaderFooterKind::Default;
        };
        let is_section_first = self
            .page_by_number(page)
            .is_some_and(|current| current.section == section.id)
            && self
                .page_by_number(page.saturating_sub(1))
                .is_none_or(|previous| previous.section != section.id);
        if is_section_first && section.title_page.unwrap_or(false) {
            return HeaderFooterKind::First;
        }
        if definitions.settings.even_and_odd_headers && page.is_multiple_of(2) {
            return HeaderFooterKind::Even;
        }
        HeaderFooterKind::Default
    }

    fn effective_running_ref(
        &self,
        section_index: usize,
        region: RunningRegion,
        kind: HeaderFooterKind,
    ) -> Option<HeaderFooterId> {
        self.document
            .definitions()
            .sections
            .iter()
            .take(section_index + 1)
            .filter_map(|section| {
                let references = match region {
                    RunningRegion::Header => &section.headers,
                    RunningRegion::Footer => &section.footers,
                };
                references
                    .iter()
                    .find(|reference| reference.kind == kind)
                    .map(|reference| reference.reference)
            })
            .next_back()
    }

    fn running_is_linked(&self, page: u32, section_index: usize, region: RunningRegion) -> bool {
        let kind = self.running_kind_for_page(page, section_index);
        crate::docs::command::sections::is_linked_to_previous(
            &self.document,
            section_index,
            region,
            kind,
        )
        .unwrap_or(false)
    }

    #[wasm_bindgen(js_name = runningBands)]
    #[must_use]
    pub fn running_bands(&self, page: u32) -> String {
        let Some((index, _)) = self.running_section(page) else {
            return "null".to_string();
        };
        let definitions = self.document.definitions();
        let Some(section) = definitions.sections.get(index) else {
            return "null".to_string();
        };
        format!(
            "{{\"section\":{},\"sectionCount\":{},\"headerTwips\":{},\"footerTwips\":{},\
\"headerLinked\":{},\"footerLinked\":{}}}",
            index + 1,
            definitions.sections.len(),
            section.page_margins.top_twips,
            section.page_margins.bottom_twips,
            self.running_is_linked(page, index, RunningRegion::Header),
            self.running_is_linked(page, index, RunningRegion::Footer),
        )
    }

    #[wasm_bindgen(js_name = objectAt)]
    #[must_use]
    pub fn object_at(&self, page: u32, x_twip: i32, y_twip: i32) -> Option<ObjectHitPayload> {
        let point = Point::new(Twip(x_twip), Twip(y_twip));
        self.object_boxes()
            .into_iter()
            .rev()
            .find(|obj| obj.page == page && obj.rect.contains(point))
            .map(|obj| object_hit_payload(obj, self.document.definitions(), true))
    }

    #[wasm_bindgen(js_name = objectDescendantAt)]
    #[must_use]
    pub fn object_descendant_at(
        &self,
        root: &str,
        page: u32,
        x_twip: i32,
        y_twip: i32,
    ) -> Option<ObjectHitPayload> {
        let root = NodeId::from_str(root).ok()?;
        let point = Point::new(Twip(x_twip), Twip(y_twip));
        self.object_boxes_including_group_children()
            .into_iter()
            .rev()
            .find(|object| {
                object.root == root
                    && object.subject != root
                    && object.page == page
                    && object.rect.contains(point)
            })
            .map(|object| object_hit_payload(object, self.document.definitions(), false))
    }

    #[wasm_bindgen(js_name = objectDescendants)]
    #[must_use]
    pub fn object_descendants(&self, root: &str) -> String {
        let Ok(root) = NodeId::from_str(root) else {
            return "[]".to_owned();
        };
        let objects: Vec<ObjectOrderEntryJson> = self
            .object_boxes_including_group_children()
            .into_iter()
            .filter(|object| object.root == root && object.subject != root)
            .map(|object| object_order_entry(object, self.document.definitions(), false))
            .collect();
        serde_json::to_string(&objects).unwrap_or_else(|_| "[]".to_owned())
    }

    #[wasm_bindgen(js_name = objectOrder)]
    #[must_use]
    pub fn object_order(&self) -> String {
        let objects: Vec<ObjectOrderEntryJson> = self
            .object_boxes()
            .into_iter()
            .map(|object| object_order_entry(object, self.document.definitions(), true))
            .collect();
        serde_json::to_string(&objects).unwrap_or_else(|_| "[]".to_owned())
    }

    #[wasm_bindgen(js_name = objectRect)]
    #[must_use]
    pub fn object_rect(&self, node: &str) -> Vec<i32> {
        let Ok(nid) = NodeId::from_str(node) else {
            return Vec::new();
        };
        self.object_box_for_subject(nid)
            .map(|obj| flat_rect(obj.page, obj.rect).to_vec())
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = objectHandles)]
    #[must_use]
    pub fn object_handles(&self, node: &str) -> Vec<i32> {
        let Ok(nid) = NodeId::from_str(node) else {
            return Vec::new();
        };
        let Some(obj) = self.object_box_for_subject(nid) else {
            return Vec::new();
        };
        if !obj.capabilities.can_resize && !obj.capabilities.can_rotate {
            return Vec::new();
        }
        let r = obj.rect;
        let (l, t) = (r.origin.x.raw(), r.origin.y.raw());
        let (w, h) = (r.size.width.raw(), r.size.height.raw());
        let (cx, cy) = (l + w / 2, t + h / 2);
        let (right, bottom) = (l + w, t + h);
        let centers = [
            (l, t),
            (cx, t),
            (right, t),
            (right, cy),
            (right, bottom),
            (cx, bottom),
            (l, bottom),
            (l, cy),
        ];
        let mut out = Vec::with_capacity((centers.len() + 1) * 4);
        for (i, (hx, hy)) in centers.into_iter().enumerate() {
            if obj.capabilities.resize_handles & (1 << i) == 0 {
                continue;
            }
            let (rx, ry) = rotate_about(hx, hy, cx, cy, obj.rotation_60k);
            out.extend_from_slice(&[obj.page as i32, rx, ry, i as i32]);
        }
        if obj.capabilities.can_rotate {
            let (rx, ry) = rotate_about(cx, t, cx, cy, obj.rotation_60k);
            out.extend_from_slice(&[obj.page as i32, rx, ry, ROTATE_HANDLE_KIND]);
        }
        out
    }

    #[wasm_bindgen(js_name = objectFrame)]
    #[must_use]
    pub fn object_frame(&self, node: &str) -> Vec<i32> {
        let Ok(nid) = NodeId::from_str(node) else {
            return Vec::new();
        };
        self.object_box_for_subject(nid)
            .map(|obj| {
                let mut out = flat_rect(obj.page, obj.rect).to_vec();
                out.push(obj.rotation_60k / 60);
                out
            })
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = setObjectExtent)]
    pub fn set_object_extent(
        &mut self,
        node: &str,
        width_emu: f64,
        height_emu: f64,
    ) -> Result<EditResult, JsValue> {
        let object = node_id(node)?;
        let width = bounded_emu(width_emu, 1, MAX_EMU, "width")?;
        let height = bounded_emu(height_emu, 1, MAX_EMU, "height")?;
        self.apply_action_caret_as(
            crate::docs::command::objects::set_extent(object, width, height).map_err(to_js)?,
            Pos::new(object, 0),
            HistoryKind::ObjectResize,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = resizeObject)]
    pub fn resize_object(
        &mut self,
        root: &str,
        left_emu: f64,
        top_emu: f64,
        width_emu: f64,
        height_emu: f64,
    ) -> Result<EditResult, JsValue> {
        let object = node_id(root)?;
        let placed = self
            .object_boxes()
            .into_iter()
            .find(|candidate| candidate.root == object)
            .ok_or_else(|| to_js(objects::NOT_PLACED.into()))?;
        let left = bounded_emu(left_emu, -MAX_EMU, MAX_EMU, "object left")?;
        let top = bounded_emu(top_emu, -MAX_EMU, MAX_EMU, "object top")?;
        let width = bounded_emu(width_emu, MIN_OBJECT_EMU, MAX_EMU, "object width")?;
        let height = bounded_emu(height_emu, MIN_OBJECT_EMU, MAX_EMU, "object height")?;
        let mut operations = Vec::with_capacity(2);

        if let Some(group) = object_group_any_surface(&self.document, object) {
            if !group_resize_supported(group) {
                return Err(to_js(objects::GROUP_RESIZE_INEXACT.into()));
            }
            let placed_width = i64::from(placed.rect.size.width.raw()) * EMU_PER_TWIP_I64;
            let placed_height = i64::from(placed.rect.size.height.raw()) * EMU_PER_TWIP_I64;
            if placed_width <= 0 || placed_height <= 0 {
                return Err(to_js(objects::GROUP_DEGENERATE.into()));
            }
            let scale_x = width as f64 / placed_width as f64;
            let scale_y = height as f64 / placed_height as f64;
            let extent = Extent {
                width_emu: scale_positive_emu(group.extent.width_emu, scale_x)?,
                height_emu: scale_positive_emu(group.extent.height_emu, scale_y)?,
            };
            let mut transform = group.transform;
            transform.offset.x_emu = scale_signed_emu(transform.offset.x_emu, scale_x)?;
            transform.offset.y_emu = scale_signed_emu(transform.offset.y_emu, scale_y)?;
            transform.extent.width_emu = scale_positive_emu(transform.extent.width_emu, scale_x)?;
            transform.extent.height_emu = scale_positive_emu(transform.extent.height_emu, scale_y)?;
            let bounds = group_content_bounds(group, transform)
                .ok_or_else(|| to_js(objects::GROUP_UNBOUNDED.into()))?;
            let anchor = page_anchor_at(
                group
                    .anchor
                    .clone()
                    .ok_or_else(|| to_js(objects::GROUP_NOT_FLOATING.into()))?,
                checked_page_offset(left as f64 - bounds.left, "group left")?,
                checked_page_offset(top as f64 - bounds.top, "group top")?,
            );
            operations.push(Operation::SetGroupGeometry {
                object,
                extent,
                transform,
            });
            operations.push(Operation::SetAnchor {
                object,
                anchor: Box::new(anchor),
            });
        } else if let Some(anchor) = object_anchor_any_surface(&self.document, object) {
            if object_resize_handles_any_surface(&self.document, object).handles
                != FLOAT_RESIZE_HANDLES
            {
                return Err(to_js(objects::FLOAT_RESIZE_INEXACT.into()));
            }
            operations.push(Operation::SetExtent {
                object,
                extent: Some(Extent {
                    width_emu: width,
                    height_emu: height,
                }),
            });
            operations.push(Operation::SetAnchor {
                object,
                anchor: Box::new(page_anchor_at(anchor, left, top)),
            });
        } else {
            if object_resize_handles_any_surface(&self.document, object).handles
                != INLINE_RESIZE_HANDLES
            {
                return Err(to_js(objects::INLINE_RESIZE_INEXACT.into()));
            }
            let current_left = i64::from(placed.rect.origin.x.raw()) * EMU_PER_TWIP_I64;
            let current_top = i64::from(placed.rect.origin.y.raw()) * EMU_PER_TWIP_I64;
            if (left - current_left).abs() > EMU_PER_TWIP_I64
                || (top - current_top).abs() > EMU_PER_TWIP_I64
            {
                return Err(to_js(objects::INLINE_RESIZE_MOVED.into()));
            }
            operations.push(Operation::SetExtent {
                object,
                extent: Some(Extent {
                    width_emu: width,
                    height_emu: height,
                }),
            });
        }

        self.apply_action_caret_as(operations, Pos::new(object, 0), HistoryKind::ObjectResize)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = objectExtent)]
    #[must_use]
    pub fn object_extent(&self, node: &str) -> Vec<f64> {
        let Ok(nid) = NodeId::from_str(node) else {
            return Vec::new();
        };
        if let Some(extent) = object_authored_extent_any_surface(&self.document, nid) {
            return vec![extent.width_emu as f64, extent.height_emu as f64];
        }
        self.object_box_for_subject(nid)
            .map(|obj| {
                vec![
                    f64::from(obj.rect.size.width.raw()) * EMU_PER_TWIP,
                    f64::from(obj.rect.size.height.raw()) * EMU_PER_TWIP,
                ]
            })
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = setObjectAnchorPosition)]
    pub fn set_object_anchor_position(
        &mut self,
        node: &str,
        left_emu: f64,
        top_emu: f64,
    ) -> Result<EditResult, JsValue> {
        let object = node_id(node)?;
        let mut anchor = object_anchor_any_surface(&self.document, object)
            .ok_or_else(|| to_js(objects::NOT_FLOATING_MOVE.into()))?;
        anchor.horizontal = AnchorHorizontal {
            relative_from: HorizontalAnchor::Page,
            position: HorizontalPosition::Offset(
                (left_emu.round() as i64).clamp(-MAX_EMU, MAX_EMU),
            ),
        };
        anchor.vertical = AnchorVertical {
            relative_from: VerticalAnchor::Page,
            position: VerticalPosition::Offset((top_emu.round() as i64).clamp(-MAX_EMU, MAX_EMU)),
        };
        self.commit_anchor(object, anchor)
    }

    #[wasm_bindgen(js_name = moveGroupChildBy)]
    pub fn move_group_child_by(
        &mut self,
        node: &str,
        dx_emu: f64,
        dy_emu: f64,
    ) -> Result<EditResult, JsValue> {
        self.move_group_child_by_inner(node, dx_emu, dy_emu)
            .map_err(to_js)
    }

    fn move_group_child_by_inner(
        &mut self,
        node: &str,
        dx_emu: f64,
        dy_emu: f64,
    ) -> Result<EditResult, String> {
        let child = NodeId::from_str(node).map_err(|_| "invalid node id".to_owned())?;
        if let Some(reference) = body_group_object_ref(self.document.body(), child)
            && reference.leaf_count == 1
            && !reference.path.is_empty()
        {
            return self.move_lone_group_by(reference.root, dx_emu, dy_emu);
        }
        let paragraph = self
            .paragraph_containing_inline_deep(child)
            .ok_or_else(|| objects::NOT_A_GROUP_CHILD.to_owned())?;
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| objects::NOT_A_GROUP_CHILD.to_owned())?;
        let mut inlines = source.inlines.clone();
        if !move_group_child_in_inlines(&mut inlines, child, dx_emu, dy_emu) {
            return Err(objects::NOT_A_GROUP_CHILD.to_owned());
        }
        let caret = Pos {
            node: paragraph,
            offset: 0,
        };
        self.apply_action_caret_as(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            caret,
            HistoryKind::ObjectMove,
        )
    }

    fn move_lone_group_by(
        &mut self,
        group: NodeId,
        dx_emu: f64,
        dy_emu: f64,
    ) -> Result<EditResult, String> {
        let (anchor, origin) = {
            let model = object_group_any_surface(&self.document, group)
                .ok_or_else(|| objects::NOT_A_GROUP_CHILD.to_owned())?;
            let anchor = model
                .anchor
                .clone()
                .ok_or_else(|| objects::LONE_SHAPE_INLINE.to_owned())?;
            let needs_origin = matches!(anchor.horizontal.position, HorizontalPosition::Align(_))
                || matches!(anchor.vertical.position, VerticalPosition::Align(_));
            let origin = if needs_origin {
                let bounds = group_content_bounds(model, model.transform)
                    .ok_or_else(|| objects::GROUP_UNBOUNDED.to_owned())?;
                let placed = self
                    .object_boxes()
                    .into_iter()
                    .find(|candidate| candidate.root == group)
                    .ok_or_else(|| objects::NOT_PLACED.to_owned())?;
                Some((
                    f64::from(placed.rect.origin.x.raw()) * EMU_PER_TWIP - bounds.left,
                    f64::from(placed.rect.origin.y.raw()) * EMU_PER_TWIP - bounds.top,
                ))
            } else {
                None
            };
            (anchor, origin)
        };

        #[allow(clippy::cast_precision_loss)]
        let moved = |current: i64, delta: f64, label: &str| {
            bounded_emu_reason(current as f64 + delta, -MAX_EMU, MAX_EMU, label)
        };
        let horizontal = match anchor.horizontal.position {
            HorizontalPosition::Offset(current) => AnchorHorizontal {
                relative_from: anchor.horizontal.relative_from,
                position: HorizontalPosition::Offset(moved(current, dx_emu, "the shape's x")?),
            },
            HorizontalPosition::Align(_) => AnchorHorizontal {
                relative_from: HorizontalAnchor::Page,
                position: HorizontalPosition::Offset(bounded_emu_reason(
                    origin.expect("an alignment axis resolved its origin").0 + dx_emu,
                    -MAX_EMU,
                    MAX_EMU,
                    "the shape's x",
                )?),
            },
        };
        let vertical = match anchor.vertical.position {
            VerticalPosition::Offset(current) => AnchorVertical {
                relative_from: anchor.vertical.relative_from,
                position: VerticalPosition::Offset(moved(current, dy_emu, "the shape's y")?),
            },
            VerticalPosition::Align(_) => AnchorVertical {
                relative_from: VerticalAnchor::Page,
                position: VerticalPosition::Offset(bounded_emu_reason(
                    origin.expect("an alignment axis resolved its origin").1 + dy_emu,
                    -MAX_EMU,
                    MAX_EMU,
                    "the shape's y",
                )?),
            },
        };
        let anchor = DrawingAnchor {
            horizontal,
            vertical,
            ..anchor
        };
        self.apply_action_caret_as(
            vec![Operation::SetAnchor {
                object: group,
                anchor: Box::new(anchor),
            }],
            Pos::new(group, 0),
            HistoryKind::ObjectMove,
        )
    }

    #[wasm_bindgen(js_name = setObjectWrap)]
    pub fn set_object_wrap(&mut self, node: &str, mode: &str) -> Result<EditResult, JsValue> {
        let object = node_id(node)?;
        let ops =
            crate::docs::command::objects::set_wrap(&self.document, object, mode).map_err(to_js)?;
        self.apply_action_caret_as(ops, Pos::new(object, 0), HistoryKind::ObjectMove)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = setImageCrop)]
    pub fn set_image_crop(
        &mut self,
        node: &str,
        insets: Option<Vec<f64>>,
    ) -> Result<EditResult, JsValue> {
        let object = node_id(node)?;
        let crop = match insets {
            None => None,
            Some(insets) if insets.len() == 4 => Some(crate::docs::command::objects::crop([
                insets[0], insets[1], insets[2], insets[3],
            ])),
            Some(_) => return Err(to_js("crop needs four inset fractions".into())),
        };
        self.apply_action_caret_as(
            crate::docs::command::objects::set_crop(object, crop),
            Pos::new(object, 0),
            HistoryKind::ObjectCrop,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = objectDescr)]
    #[must_use]
    pub fn object_descr(&self, node: &str) -> Option<String> {
        let object = node_id(node).ok()?;
        object_descr(&self.document, object)
    }

    #[wasm_bindgen(js_name = objectCrop)]
    #[must_use]
    pub fn object_crop(&self, node: &str) -> Option<Vec<f64>> {
        let object = node_id(node).ok()?;
        for blocks in surface_block_lists(&self.document) {
            if let Some(crop) = object_crop_for_blocks(blocks, object) {
                let crop = crop.unwrap_or_default();
                return Some(vec![
                    f64::from(crop.left) / f64::from(CROP_FULL),
                    f64::from(crop.top) / f64::from(CROP_FULL),
                    f64::from(crop.right) / f64::from(CROP_FULL),
                    f64::from(crop.bottom) / f64::from(CROP_FULL),
                ]);
            }
        }
        None
    }

    #[wasm_bindgen(js_name = setObjectDescr)]
    pub fn set_object_descr(
        &mut self,
        node: &str,
        descr: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let object = node_id(node)?;
        self.apply_action_caret_as(
            crate::docs::command::objects::set_alt_text(object, descr),
            Pos::new(object, 0),
            HistoryKind::ObjectAltText,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = textBoxBodyProperties)]
    pub fn text_box_body_properties(&self, node: &str) -> String {
        let Some(object) = NodeId::from_str(node).ok() else {
            return String::new();
        };
        text_box_body_properties(&self.document, object)
            .and_then(|properties| serde_json::to_string(&properties).ok())
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = setTextBoxBodyProperties)]
    pub fn set_text_box_body_properties(
        &mut self,
        node: &str,
        properties: String,
    ) -> Result<EditResult, JsValue> {
        let object = node_id(node)?;
        let properties: TextBoxBodyProperties = serde_json::from_str(&properties)
            .map_err(|err| to_js(format!("invalid text-box body properties: {err}")))?;
        self.apply_action_caret_as(
            vec![Operation::SetTextBoxBody { object, properties }],
            Pos::new(object, 0),
            HistoryKind::ObjectResize,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertImage)]
    pub fn insert_image(
        &mut self,
        node: &str,
        offset: u32,
        bytes: Vec<u8>,
        width_emu: f64,
        height_emu: f64,
        mime: String,
    ) -> Result<EditResult, JsValue> {
        if image_part_type(&mime).is_none() {
            return Err(to_js(format!("unsupported image type {mime:?}")));
        }
        if bytes.is_empty() {
            return Err(to_js("the image has no bytes".into()));
        }
        let owner = node_id(node)?;
        let width = bounded_emu(width_emu, 1, MAX_EMU, "width")?;
        let height = bounded_emu(height_emu, 1, MAX_EMU, "height")?;
        let ids = &mut self.edit_ids;
        let picture = crate::docs::command::objects::insert_picture(
            Pos::new(owner, offset),
            &mime,
            width,
            height,
            &mut || ids.next_id().ok(),
        )
        .map_err(to_js)?;
        self.resources.insert(picture.part_name, bytes);
        self.apply_action_caret_as(
            picture.operations,
            Pos::new(owner, offset),
            HistoryKind::ObjectInsert,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertTextBox)]
    pub fn insert_text_box(&mut self, node: &str, offset: u32) -> Result<EditResult, JsValue> {
        use crate::docs::model::v1::{Extent, TextBox, TextBoxBodyProperties};

        let owner = node_id(node)?;
        let exhausted = || to_js("id space exhausted".into());
        let box_id = self.edit_ids.next_id().map_err(|_| exhausted())?;
        let paragraph_id = self.edit_ids.next_id().map_err(|_| exhausted())?;
        let extent = Extent {
            width_emu: 2_743_200,
            height_emu: 914_400,
        };
        let text_box = TextBox {
            hyperlink: None,
            id: box_id,
            anchor: Some(new_object_anchor()),
            relative_height: Some(self.next_float_z()),
            extent: Some(extent),
            fill: Some(Fill::Solid(Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            })),
            border: Some(ShapeStroke {
                color: Rgba {
                    r: 0x2a,
                    g: 0x2a,
                    b: 0x2a,
                    a: 255,
                },
                width_emu: 9_525,
                dash: None,
                head_end: None,
                tail_end: None,
            }),
            body_properties: TextBoxBodyProperties::default(),
            blocks: vec![BlockNode::Paragraph(Paragraph {
                id: paragraph_id,
                properties: ParagraphProperties::default().into(),
                inlines: Vec::new(),
            })],
            shadow: None,
        };
        self.apply_action_caret_as(
            vec![Operation::InsertInlineObject {
                at: Pos::new(owner, offset),
                node: Box::new(InlineNode::TextBox(Box::new(text_box))),
            }],
            Pos::new(paragraph_id, 0),
            HistoryKind::ObjectInsert,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertShape)]
    pub fn insert_shape(
        &mut self,
        node: &str,
        offset: u32,
        geometry: &str,
    ) -> Result<EditResult, JsValue> {
        use crate::docs::model::v1::{
            Extent, GroupChild, GroupShape, GroupTransform, PointEmu, ShapeGeometry,
            WordprocessingGroup,
        };

        let geometry = match geometry {
            "rectangle" => ShapeGeometry::Rectangle,
            "roundRectangle" => ShapeGeometry::RoundRectangle,
            "rightTriangle" => ShapeGeometry::RightTriangle,
            token => ShapeGeometry::from_preset_token(token)
                .ok_or_else(|| to_js(format!("unknown shape {token:?}")))?,
        };
        let owner = node_id(node)?;
        let exhausted = || to_js("id space exhausted".into());
        let group_id = self.edit_ids.next_id().map_err(|_| exhausted())?;
        let shape_id = self.edit_ids.next_id().map_err(|_| exhausted())?;
        let extent = Extent {
            width_emu: 1_828_800,
            height_emu: 914_400,
        };
        let shape = GroupShape {
            hyperlink: None,
            id: shape_id,
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent,
            geometry,
            preset: None,
            adjustments: Vec::new(),
            path: None,
            fill: (geometry != ShapeGeometry::Line).then_some(Fill::Solid(Rgba {
                r: 0xc9,
                g: 0xd7,
                b: 0xf0,
                a: 255,
            })),
            stroke: Some(ShapeStroke {
                color: Rgba {
                    r: 0x2a,
                    g: 0x4b,
                    b: 0x8d,
                    a: 255,
                },
                width_emu: 12_700,
                dash: None,
                head_end: None,
                tail_end: None,
            }),
            flip_h: false,
            flip_v: false,
            rotation: None,
            shadow: None,
        };
        let group = WordprocessingGroup {
            hyperlink: None,
            id: group_id,
            anchor: Some(new_object_anchor()),
            relative_height: Some(self.next_float_z()),
            extent,
            transform: GroupTransform {
                offset: PointEmu { x_emu: 0, y_emu: 0 },
                extent,
                child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                child_extent: extent,
                flip_h: false,
                flip_v: false,
                rotation: None,
            },
            children: vec![GroupChild::Shape(shape)],
        };
        self.apply_action_as(
            vec![Operation::InsertInlineObject {
                at: Pos::new(owner, offset),
                node: Box::new(InlineNode::Group(Box::new(group))),
            }],
            HistoryKind::ObjectInsert,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteObject)]
    pub fn delete_object(&mut self, node: &str) -> Result<EditResult, JsValue> {
        let object = node_id(node)?;
        self.apply_action(crate::docs::command::objects::delete_object(object))
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertChart)]
    pub fn insert_chart(
        &mut self,
        node: &str,
        offset: u32,
        kind: &str,
    ) -> Result<EditResult, JsValue> {
        chart_group_for_kind(kind).ok_or_else(|| to_js(unpainted_chart_refusal(kind)))?;
        let owner = node_id(node)?;
        let ids = &mut self.edit_ids;
        let ops =
            crate::docs::command::charts::insert_chart(Pos::new(owner, offset), kind, &mut || {
                ids.next_id().ok()
            })
            .map_err(to_js)?;
        self.apply_action_caret_as(ops, Pos::new(owner, offset), HistoryKind::ChartInsert)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = objectWrap)]
    #[must_use]
    pub fn object_wrap(&self, node: &str) -> String {
        let Ok(object) = NodeId::from_str(node) else {
            return String::new();
        };
        let Some(anchor) = object_anchor_any_surface(&self.document, object) else {
            return String::new();
        };
        match anchor.wrap {
            WrapMode::Square => "square",
            WrapMode::Tight => "tight",
            WrapMode::Through => "through",
            WrapMode::TopAndBottom => "topAndBottom",
            WrapMode::None if anchor.behind_doc => "behind",
            WrapMode::None => "front",
        }
        .to_string()
    }

    #[wasm_bindgen(js_name = caretRect)]
    #[must_use]
    pub fn caret_rect(&self, node: &str, offset: u32) -> Vec<i32> {
        let Some(pos) = parse_pos(node, offset) else {
            return Vec::new();
        };
        LayoutSnapshot::new(self.painted_layout())
            .caret_rect_on(self.view_pos(pos), self.edit_context.running_page())
            .map(|(page, rect)| flat_rect(page, rect).to_vec())
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = selectionRects)]
    #[must_use]
    pub fn selection_rects(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Vec<i32> {
        let Ok((start, end)) = self.order_endpoints(start_node, start_offset, end_node, end_offset)
        else {
            return Vec::new();
        };
        let range = ModelRange::new(
            self.view_pos(ModelPos::new(start.node, start.offset)),
            self.view_pos(ModelPos::new(end.node, end.offset)),
        );
        let mut out = Vec::new();
        for (page, rect) in LayoutSnapshot::new(self.painted_layout())
            .selection_rects_on(range, self.edit_context.running_page())
        {
            out.extend_from_slice(&flat_rect(page, rect));
        }
        out
    }

    #[wasm_bindgen(js_name = proofWindow)]
    #[must_use]
    pub fn proof_window(&self, first_page: u32, last_page: u32) -> String {
        let rows: Vec<serde_json::Value> = self
            .window_paragraphs(first_page, last_page)
            .into_iter()
            .map(|(node, text, language)| {
                serde_json::json!({ "node": node.to_string(), "text": text, "language": language })
            })
            .collect();
        serde_json::Value::Array(rows).to_string()
    }

    #[wasm_bindgen(js_name = decorationRectsOnPages)]
    #[must_use]
    pub fn decoration_rects_on_pages(
        &self,
        first_page: u32,
        last_page: u32,
        ranges_json: &str,
    ) -> Vec<i32> {
        let ranges: Vec<(String, u32, u32)> = serde_json::from_str(ranges_json).unwrap_or_default();
        let window = LayoutSnapshot::new(self.painted_layout()).page_window(first_page, last_page);
        let mut out = Vec::new();
        for (node, start, end) in ranges {
            let Ok(node) = NodeId::from_str(&node) else {
                out.push(0);
                continue;
            };
            let (start, end) = (start.min(end), start.max(end));
            let range = ModelRange::new(
                self.view_pos(ModelPos::new(node, start)),
                self.view_pos(ModelPos::new(node, end)),
            );
            let rects = window.decoration_rects(range);
            out.push(i32::try_from(rects.len()).unwrap_or(i32::MAX));
            for (page, rect) in rects {
                out.extend_from_slice(&flat_rect(page, rect));
            }
        }
        out
    }

    fn window_paragraphs(&self, first_page: u32, last_page: u32) -> Vec<(NodeId, String, String)> {
        let wanted: std::collections::HashSet<NodeId> = LayoutSnapshot::new(self.painted_layout())
            .body_paragraphs_on_pages(first_page, last_page)
            .into_iter()
            .collect();
        let body = self.document.body();
        if wanted.is_empty() || body.is_empty() {
            return Vec::new();
        }
        let holds = |index: usize| -> bool {
            #[cfg(test)]
            PROOF_BLOCKS_EXAMINED.with(|n| n.set(n.get() + 1));
            let mut found = false;
            visit_paragraphs(std::slice::from_ref(&body[index]), &mut |paragraph| {
                found |= wanted.contains(&paragraph.id);
            });
            found
        };
        let finger = PROOF_FINGER.with(std::cell::Cell::get).min(body.len() - 1);
        let mut hit = None;
        for distance in 0..body.len() {
            if let Some(index) = finger.checked_add(distance).filter(|i| *i < body.len())
                && holds(index)
            {
                hit = Some(index);
                break;
            }
            if let Some(index) = finger.checked_sub(distance).filter(|_| distance > 0)
                && holds(index)
            {
                hit = Some(index);
                break;
            }
            if distance > finger && finger + distance >= body.len() {
                break;
            }
        }
        let Some(hit) = hit else {
            return Vec::new();
        };
        const GAP: usize = 4;
        let mut start = hit;
        let mut misses = 0;
        let mut index = hit;
        while index > 0 && misses < GAP {
            index -= 1;
            if holds(index) {
                start = index;
                misses = 0;
            } else {
                misses += 1;
            }
        }
        let mut end = hit;
        misses = 0;
        index = hit;
        while index + 1 < body.len() && misses < GAP {
            index += 1;
            if holds(index) {
                end = index;
                misses = 0;
            } else {
                misses += 1;
            }
        }
        PROOF_FINGER.with(|finger| finger.set(start));
        let cascade = StyleCascade::new(self.document.definitions());
        let mut rows = Vec::new();
        visit_paragraphs(&body[start..=end], &mut |paragraph| {
            if !wanted.contains(&paragraph.id) {
                return;
            }
            let text = node_plain_text(&paragraph.inlines);
            let length = u32::try_from(text.len()).unwrap_or(u32::MAX);
            let language = shared_language_of_paragraph(&cascade, paragraph, 0, length);
            rows.push((paragraph.id, text, language));
        });
        rows
    }

    #[wasm_bindgen(js_name = copyText)]
    #[must_use]
    pub fn copy_text(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> String {
        let Some(range) = parse_range(start_node, start_offset, end_node, end_offset) else {
            return String::new();
        };
        self.copy_text_inner(range)
    }

    #[wasm_bindgen(js_name = copyRichRuns)]
    #[must_use]
    pub fn copy_rich_runs(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> String {
        let Some(range) = parse_range(start_node, start_offset, end_node, end_offset) else {
            return "[]".to_string();
        };
        serde_json::to_string(&self.copy_rich_runs_inner(range))
            .unwrap_or_else(|_| "[]".to_string())
    }

    #[wasm_bindgen(js_name = pasteRichRuns)]
    pub fn paste_rich_runs(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        runs_json: String,
    ) -> Result<EditResult, JsValue> {
        let runs: Vec<ClipboardRun> = serde_json::from_str(&runs_json)
            .map_err(|e| to_js(format!("invalid clipboard payload: {e}")))?;
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let (mut ops, start) = self.selection_delete_plan(start, end).map_err(to_js)?;

        let mut cursor = start;
        for run in &runs {
            if run.paragraph_break {
                let new_id = self
                    .edit_ids
                    .next_id()
                    .map_err(|_| to_js("id space exhausted".into()))?;
                ops.push(Operation::SplitParagraph {
                    at: cursor,
                    new_id,
                    properties: None,
                });
                cursor = Pos::new(new_id, 0);
                continue;
            }
            if run.text.is_empty() {
                continue;
            }
            let insert_start = cursor;
            let insert_end = Pos::new(cursor.node, cursor.offset + run.text.len() as u32);
            ops.push(Operation::InsertText {
                at: insert_start,
                text: run.text.clone(),
            });
            let underline_style = run
                .underline_style
                .as_deref()
                .map(parse_underline_style)
                .transpose()
                .map_err(to_js)?;
            let underline_color = run
                .underline_color
                .as_deref()
                .map(|color| {
                    parse_hex_color(color)
                        .ok_or_else(|| format!("invalid clipboard underline color: {color}"))
                })
                .transpose()
                .map_err(to_js)?
                .map(Some);
            let delta = FormatDelta {
                bold: run.bold,
                italic: run.italic,
                underline: run.underline,
                underline_style,
                underline_color,
                strike: run.strike,
                color: run.color.as_deref().and_then(parse_hex_color),
                highlight: run.highlight.as_deref().map(parse_highlight),
                size_half_points: run.size_half_points,
                vertical_alignment: run.vert_align.as_deref().map(|v| match v {
                    "super" => VerticalAlignment::Superscript,
                    "sub" => VerticalAlignment::Subscript,
                    _ => VerticalAlignment::Baseline,
                }),
                font: run.font.clone(),
                rtl: None,
                character: None,
            };
            if delta != FormatDelta::default() {
                ops.push(Operation::FormatText {
                    range: EditRange {
                        start: insert_start,
                        end: insert_end,
                    },
                    delta,
                });
            }
            if let Some(href) = &run.href {
                let ids = &mut self.edit_ids;
                ops.extend(
                    crate::docs::command::links::link_range(
                        EditRange {
                            start: insert_start,
                            end: insert_end,
                        },
                        href,
                        None,
                        &mut || ids.next_id().ok(),
                    )
                    .map_err(to_js)?,
                );
            }
            cursor = insert_end;
        }
        if ops.is_empty() {
            return Err(to_js(
                refused!(
                    "paste.clipboard-empty",
                    "There is nothing on the clipboard to paste."
                )
                .into(),
            ));
        }
        self.apply_action_caret_as(ops, cursor, HistoryKind::Paste)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = copyStructured)]
    #[must_use]
    pub fn copy_structured(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> String {
        let Some(range) = parse_range(start_node, start_offset, end_node, end_offset) else {
            return String::new();
        };
        let body = self.document.body();
        let (Some(si), Some(ei)) = (
            body.iter().position(|b| block_holds(b, range.start.node)),
            body.iter().position(|b| block_holds(b, range.end.node)),
        ) else {
            return String::new();
        };
        let (lo, hi) = (si.min(ei), si.max(ei));
        let selected = &body[lo..=hi];
        if !selected
            .iter()
            .all(|b| matches!(b, BlockNode::Paragraph(_) | BlockNode::Table(_)))
        {
            return String::new();
        }
        let worth_preserving = selected.iter().any(|b| match b {
            BlockNode::Table(_) => true,
            BlockNode::Paragraph(p) => p.properties.numbering.is_some(),
            _ => false,
        });
        if !worth_preserving {
            return String::new();
        }
        serde_json::to_string(&StructuredClipboard {
            blocks: selected.to_vec(),
        })
        .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = pasteStructured)]
    pub fn paste_structured(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        fragment_json: String,
    ) -> Result<EditResult, JsValue> {
        let fragment: StructuredClipboard = serde_json::from_str(&fragment_json)
            .map_err(|e| to_js(format!("invalid structured clipboard payload: {e}")))?;
        if fragment.blocks.is_empty() {
            return Err(to_js(
                refused!(
                    "paste.clipboard-empty",
                    "There is nothing on the clipboard to paste."
                )
                .into(),
            ));
        }
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        if start != end {
            return Err(to_js("structured paste needs a collapsed caret".into()));
        }
        let body = self.document.body();
        let Some(block_index) = body.iter().position(|b| block_holds(b, start.node)) else {
            return Err(to_js(
                refused!(
                    "paste.body-only",
                    "This content can only be pasted into the document body."
                )
                .into(),
            ));
        };
        let Some(BlockNode::Paragraph(caret_paragraph)) = body.get(block_index) else {
            return Err(to_js(
                refused!(
                    "paste.body-paragraph-only",
                    "This content can only be pasted into an ordinary body paragraph."
                )
                .into(),
            ));
        };
        if caret_paragraph.id != start.node {
            return Err(to_js(
                refused!(
                    "paste.body-paragraph-only",
                    "This content can only be pasted into an ordinary body paragraph."
                )
                .into(),
            ));
        }
        let paragraph_len = node_plain_text(&caret_paragraph.inlines).len() as u32;

        let mut report = CloneReport::default();
        let mut blocks = Vec::with_capacity(fragment.blocks.len());
        for block in &fragment.blocks {
            blocks.push(self.fresh_block(block, &mut report).map_err(to_js)?);
        }

        let mut ops = Vec::new();
        let mut split = None;
        let insert_index = if start.offset == 0 {
            block_index as u32
        } else if start.offset >= paragraph_len {
            block_index as u32 + 1
        } else {
            let new_id = self
                .edit_ids
                .next_id()
                .map_err(|_| to_js("id space exhausted".into()))?;
            split = Some(new_id);
            ops.push(Operation::SplitParagraph {
                at: start,
                new_id,
                properties: None,
            });
            block_index as u32 + 1
        };
        let caret = self
            .paste_landing(&mut blocks, start, block_index, split)
            .map_err(to_js)?;
        ops.push(Operation::InsertBlocks {
            container: None,
            index: insert_index,
            blocks,
        });
        let mut result = self
            .apply_action_caret_as(ops, caret, HistoryKind::Paste)
            .map_err(to_js)?;
        result.paste_loss = report.kinds().into_iter().map(str::to_owned).collect();
        Ok(result)
    }

    #[wasm_bindgen(js_name = pasteExternalStructured)]
    pub fn paste_external_structured(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        fragment_json: String,
    ) -> Result<EditResult, JsValue> {
        let fragment: ExternalFragment = serde_json::from_str(&fragment_json)
            .map_err(|e| to_js(format!("invalid external structured payload: {e}")))?;
        if fragment.blocks.is_empty() {
            return Err(to_js(
                refused!(
                    "paste.clipboard-empty",
                    "There is nothing on the clipboard to paste."
                )
                .into(),
            ));
        }
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        if start != end {
            return Err(to_js("structured paste needs a collapsed caret".into()));
        }
        let body = self.document.body();
        let Some(block_index) = body.iter().position(|b| block_holds(b, start.node)) else {
            return Err(to_js(
                refused!(
                    "paste.body-only",
                    "This content can only be pasted into the document body."
                )
                .into(),
            ));
        };
        let Some(BlockNode::Paragraph(caret_paragraph)) = body.get(block_index) else {
            return Err(to_js(
                refused!(
                    "paste.body-paragraph-only",
                    "This content can only be pasted into an ordinary body paragraph."
                )
                .into(),
            ));
        };
        if caret_paragraph.id != start.node {
            return Err(to_js(
                refused!(
                    "paste.body-paragraph-only",
                    "This content can only be pasted into an ordinary body paragraph."
                )
                .into(),
            ));
        }
        let paragraph_len = node_plain_text(&caret_paragraph.inlines).len() as u32;

        let mut install = Vec::new();
        let mut blocks = Vec::with_capacity(fragment.blocks.len());
        for block in &fragment.blocks {
            blocks.push(
                self.build_external_block(block, &mut install)
                    .map_err(to_js)?,
            );
        }
        if blocks.is_empty() {
            return Err(to_js(
                refused!(
                    "paste.clipboard-empty",
                    "There is nothing on the clipboard to paste."
                )
                .into(),
            ));
        }
        let mut ops = install;
        let mut split = None;
        let insert_index = if start.offset == 0 {
            block_index as u32
        } else if start.offset >= paragraph_len {
            block_index as u32 + 1
        } else {
            let new_id = self
                .edit_ids
                .next_id()
                .map_err(|_| to_js("id space exhausted".into()))?;
            split = Some(new_id);
            ops.push(Operation::SplitParagraph {
                at: start,
                new_id,
                properties: None,
            });
            block_index as u32 + 1
        };
        let caret = self
            .paste_landing(&mut blocks, start, block_index, split)
            .map_err(to_js)?;
        ops.push(Operation::InsertBlocks {
            container: None,
            index: insert_index,
            blocks,
        });
        self.apply_action_caret_as(ops, caret, HistoryKind::Paste)
            .map_err(to_js)
    }

    fn build_external_block(
        &mut self,
        block: &ExternalBlock,
        install: &mut Vec<Operation>,
    ) -> Result<BlockNode, String> {
        let exhausted = || "id space exhausted".to_string();
        match block {
            ExternalBlock::Paragraph {
                runs,
                list,
                heading,
            } => {
                let inlines = self.external_run_inlines(runs)?;
                let mut properties = ParagraphProperties::default();
                if let Some(level) = heading {
                    properties.style_ref = Some(self.pasted_heading_style(*level, install)?);
                }
                if let Some(list) = list {
                    let (instance, mut ops) = self.ensure_list(list.ordered)?;
                    install.append(&mut ops);
                    properties.numbering = Some(NumberingRef {
                        instance,
                        level: list.level.min(8),
                    });
                }
                let id = self.edit_ids.next_id().map_err(|_| exhausted())?;
                Ok(BlockNode::Paragraph(Paragraph {
                    id,
                    properties: properties.into(),
                    inlines,
                }))
            }
            ExternalBlock::Table { rows } => self.build_external_table(rows, install),
        }
    }

    fn build_external_table(
        &mut self,
        rows: &[Vec<ExternalCell>],
        install: &mut Vec<Operation>,
    ) -> Result<BlockNode, String> {
        let exhausted = || "id space exhausted".to_string();
        if rows.is_empty() {
            return Err("table has no rows".into());
        }
        let cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let c = &self.default_config;
        let content_w =
            (c.page_size.width.raw() - c.margin_start.raw() - c.margin_end.raw()).max(cols as i32);
        let col_w = content_w / cols as i32;
        let grid = (0..cols)
            .map(|_| GridColumn {
                width_twips: Some(col_w),
            })
            .collect();

        let mut table_rows = Vec::with_capacity(rows.len());
        for row in rows {
            let mut cells = Vec::with_capacity(cols);
            for col in 0..cols {
                let cell_id = self.edit_ids.next_id().map_err(|_| exhausted())?;
                let mut blocks = Vec::new();
                if let Some(cell) = row.get(col) {
                    for inner in &cell.blocks {
                        blocks.push(self.build_external_block(inner, install)?);
                    }
                }
                if blocks.is_empty() {
                    let pid = self.edit_ids.next_id().map_err(|_| exhausted())?;
                    blocks.push(BlockNode::Paragraph(Paragraph {
                        id: pid,
                        properties: ParagraphProperties::default().into(),
                        inlines: Vec::new(),
                    }));
                }
                cells.push(TableCell {
                    id: cell_id,
                    properties: TableCellProperties {
                        width: Some(TableWidth::dxa(col_w)),
                        ..TableCellProperties::default()
                    },
                    blocks,
                });
            }
            let row_id = self.edit_ids.next_id().map_err(|_| exhausted())?;
            table_rows.push(TableRow {
                id: row_id,
                properties: Default::default(),
                cells,
            });
        }

        let mut properties = TableProperties::default();
        set_table_borders_preset(&mut properties.borders, "all", || {
            border_edge("single", 0, 0, 0, 4)
        });
        let table_id = self.edit_ids.next_id().map_err(|_| exhausted())?;
        Ok(BlockNode::Table(Box::new(Table {
            id: table_id,
            grid,
            grid_change: None,
            properties,
            rows: table_rows,
        })))
    }

    fn external_run_inlines(&mut self, runs: &[ClipboardRun]) -> Result<Vec<InlineNode>, String> {
        let exhausted = || "id space exhausted".to_string();
        let mut out = Vec::new();
        for run in runs {
            if run.paragraph_break || run.text.is_empty() {
                continue;
            }
            let underline_style = run
                .underline_style
                .as_deref()
                .map(parse_underline_style)
                .transpose()?;
            let underline_color = run
                .underline_color
                .as_deref()
                .map(|color| {
                    parse_hex_color(color)
                        .ok_or_else(|| format!("invalid clipboard underline color: {color}"))
                })
                .transpose()?
                .map(Some);
            let delta = FormatDelta {
                bold: run.bold,
                italic: run.italic,
                underline: run.underline,
                underline_style,
                underline_color,
                strike: run.strike,
                color: run.color.as_deref().and_then(parse_hex_color),
                highlight: run.highlight.as_deref().map(parse_highlight),
                size_half_points: run.size_half_points,
                vertical_alignment: run.vert_align.as_deref().map(|v| match v {
                    "super" => VerticalAlignment::Superscript,
                    "sub" => VerticalAlignment::Subscript,
                    _ => VerticalAlignment::Baseline,
                }),
                font: run.font.clone(),
                rtl: None,
                character: None,
            };
            let mut props = RunProperties::default();
            delta.apply_to(&mut props);
            let run_id = self.edit_ids.next_id().map_err(|_| exhausted())?;
            let run_node = InlineNode::Run(Run {
                id: run_id,
                properties: props.into(),
                text: run.text.clone(),
            });
            if let Some(href) = &run.href {
                let target = if let Some(anchor) = href.strip_prefix('#') {
                    HyperlinkTarget::Internal(InternalTarget {
                        anchor: anchor.to_owned(),
                    })
                } else {
                    HyperlinkTarget::External(ExternalTarget {
                        url: href.clone(),
                        anchor: None,
                    })
                };
                let hid = self.edit_ids.next_id().map_err(|_| exhausted())?;
                out.push(InlineNode::Hyperlink(Box::new(Hyperlink {
                    id: hid,
                    target,
                    tooltip: None,
                    inlines: vec![run_node],
                    history: false,
                })));
            } else {
                out.push(run_node);
            }
        }
        Ok(out)
    }

    #[wasm_bindgen(js_name = findText)]
    #[must_use]
    pub fn find_text(
        &self,
        query: &str,
        start_node: &str,
        start_offset: u32,
        forward: bool,
        match_case: bool,
    ) -> TextMatch {
        if query.is_empty() {
            return TextMatch::none();
        }
        let mut nodes = Vec::new();
        collect_block_text_all_surfaces(&self.document, &mut nodes);
        if nodes.is_empty() {
            return TextMatch::none();
        }
        let start_idx = NodeId::from_str(start_node)
            .ok()
            .and_then(|nid| nodes.iter().position(|(id, _)| *id == nid))
            .unwrap_or(0);
        let start_offset = start_offset as usize;
        find_text_match(&nodes, query, start_idx, start_offset, forward, match_case)
            .unwrap_or_else(TextMatch::none)
    }

    #[wasm_bindgen(js_name = splitParagraph)]
    pub fn split_paragraph(&mut self, node: &str, offset: u32) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let new_id = self
            .edit_ids
            .next_id()
            .map_err(|_| to_js("id space exhausted".into()))?;
        self.apply(Operation::SplitParagraph {
            at: Pos::new(nid, offset),
            new_id,
            properties: None,
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertText)]
    pub fn insert_text(
        &mut self,
        node: &str,
        offset: u32,
        text: String,
    ) -> Result<EditResult, JsValue> {
        let node = node_id(node)?;
        self.apply(Operation::InsertText {
            at: Pos::new(node, offset),
            text,
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteRange)]
    pub fn delete_range(
        &mut self,
        node: &str,
        start: u32,
        end: u32,
    ) -> Result<EditResult, JsValue> {
        let node = node_id(node)?;
        self.apply(Operation::DeleteText {
            range: EditRange {
                start: Pos::new(node, start),
                end: Pos::new(node, end),
            },
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = setHyperlink)]
    pub fn set_hyperlink(
        &mut self,
        node: &str,
        start: u32,
        end: u32,
        target: String,
        tooltip: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let node = node_id(node)?;
        let ids = &mut self.edit_ids;
        let ops = crate::docs::command::links::set_hyperlink(
            node,
            start,
            end,
            &target,
            tooltip,
            &mut || ids.next_id().ok(),
        )
        .map_err(to_js)?;
        self.apply_action(ops).map_err(to_js)
    }

    #[wasm_bindgen(js_name = removeHyperlink)]
    pub fn remove_hyperlink(
        &mut self,
        node: &str,
        start: u32,
        end: u32,
    ) -> Result<EditResult, JsValue> {
        let node = node_id(node)?;
        self.apply_action(crate::docs::command::links::remove_hyperlink(
            node, start, end,
        ))
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertFootnote)]
    pub fn insert_footnote(&mut self, node: &str, offset: u32) -> Result<EditResult, JsValue> {
        self.insert_note(NoteKind::Footnote, node, offset)
    }

    #[wasm_bindgen(js_name = shapeFormat)]
    pub fn shape_format(&self, shape: &str) -> Result<Option<ShapeFormat>, JsValue> {
        let node = node_id(shape)?;
        let Some(shape) = find_shape(&self.document, node) else {
            return Ok(
                crate::docs::edit::picture_border(&self.document, node).map(|border| ShapeFormat {
                    fill: None,
                    outline: border.map(|stroke| hex_of(stroke.color)),
                    #[allow(clippy::cast_precision_loss)]
                    outline_width_emu: border.map(|stroke| stroke.width_emu as f64),
                    outline_dash: border.map(dash_token),
                    head_end: border.map(|stroke| line_end_token(stroke.head_end)),
                    tail_end: border.map(|stroke| line_end_token(stroke.tail_end)),
                }),
            );
        };
        Ok(Some(ShapeFormat {
            fill: shape.fill.as_ref().map(|fill| hex_of(fill.flat_color())),
            outline: shape.stroke.map(|stroke| hex_of(stroke.color)),
            #[allow(clippy::cast_precision_loss)]
            outline_width_emu: shape.stroke.map(|stroke| stroke.width_emu as f64),
            outline_dash: shape.stroke.map(dash_token),
            head_end: shape.stroke.map(|stroke| line_end_token(stroke.head_end)),
            tail_end: shape.stroke.map(|stroke| line_end_token(stroke.tail_end)),
        }))
    }

    #[wasm_bindgen(js_name = setShapeFill)]
    pub fn set_shape_fill(
        &mut self,
        shape: &str,
        rgba: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let node = node_id(shape)?;
        let color = match rgba {
            Some(text) => Some(shape_rgba(&text)?),
            None => None,
        };
        self.apply_action_as(
            crate::docs::command::objects::set_shape_fill(node, color),
            HistoryKind::Formatting,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = setShapeGradient)]
    pub fn set_shape_gradient(
        &mut self,
        shape: &str,
        from: &str,
        to: &str,
        angle_degrees: Option<f64>,
    ) -> Result<EditResult, JsValue> {
        self.set_shape_gradient_inner(shape, from, to, angle_degrees)
            .map_err(to_js)
    }

    pub(crate) fn set_shape_gradient_inner(
        &mut self,
        shape: &str,
        from: &str,
        to: &str,
        angle_degrees: Option<f64>,
    ) -> Result<EditResult, String> {
        let node = NodeId::from_str(shape).map_err(|_| "invalid node id".to_owned())?;
        if find_shape(&self.document, node).is_none() {
            return Err(SHAPE_FILL_NOT_A_SHAPE.to_owned());
        }
        let colour = |hex: &str| {
            parse_hex_color(hex)
                .map(|rgb| Rgba {
                    r: rgb.r,
                    g: rgb.g,
                    b: rgb.b,
                    a: 255,
                })
                .ok_or_else(|| format!("invalid color: {hex}"))
        };
        self.apply_action_as(
            crate::docs::command::objects::set_shape_gradient(
                node,
                colour(from)?,
                colour(to)?,
                angle_degrees,
            ),
            HistoryKind::Formatting,
        )
    }

    #[wasm_bindgen(js_name = setShapeOutline)]
    pub fn set_shape_outline(
        &mut self,
        shape: &str,
        rgba: Option<String>,
        width_emu: Option<f64>,
    ) -> Result<EditResult, JsValue> {
        let node = node_id(shape)?;
        let color = match rgba {
            Some(text) => Some(shape_rgba(&text)?),
            None => None,
        };
        self.apply_action_as(
            crate::docs::command::objects::set_shape_outline(
                &self.document,
                node,
                color,
                width_emu,
            ),
            HistoryKind::Formatting,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = setShapeOutlineStyle)]
    pub fn set_shape_outline_style(
        &mut self,
        shape: &str,
        dash: Option<String>,
        head_end: Option<String>,
        tail_end: Option<String>,
    ) -> Result<EditResult, JsValue> {
        self.set_shape_outline_style_inner(
            shape,
            dash.as_deref(),
            head_end.as_deref(),
            tail_end.as_deref(),
        )
        .map_err(to_js)
    }

    pub(crate) fn set_shape_outline_style_inner(
        &mut self,
        shape: &str,
        dash: Option<&str>,
        head_end: Option<&str>,
        tail_end: Option<&str>,
    ) -> Result<EditResult, String> {
        let node = NodeId::from_str(shape).map_err(|_| "invalid node id".to_owned())?;
        if find_shape(&self.document, node).is_none()
            && crate::docs::edit::picture_border(&self.document, node).is_none()
        {
            return Err(SHAPE_OUTLINE_NOT_A_SHAPE.to_owned());
        }
        let dash = match dash {
            None => None,
            Some("solid") => Some(None),
            Some(token) => Some(Some(outline_token::<DashStyle>(token)?)),
        };
        let end = |token: Option<&str>| -> Result<Option<Option<LineEnd>>, String> {
            Ok(match token {
                None => None,
                Some("none") => Some(None),
                Some(token) => Some(Some(LineEnd {
                    kind: outline_token::<LineEndKind>(token)?,
                    width: None,
                    length: None,
                })),
            })
        };
        let head_end = end(head_end)?;
        let tail_end = end(tail_end)?;
        self.apply_action_as(
            crate::docs::command::objects::set_shape_outline_style(
                &self.document,
                node,
                dash,
                head_end,
                tail_end,
            ),
            HistoryKind::Formatting,
        )
    }

    #[wasm_bindgen(js_name = runningVariants)]
    #[must_use]
    pub fn running_variants(&self, page: u32) -> String {
        let definitions = self.document.definitions();
        let first_page = self
            .running_section(page)
            .and_then(|(index, _)| definitions.sections.get(index))
            .and_then(|section| section.title_page)
            .unwrap_or(false);
        format!(
            "{{\"firstPage\":{},\"evenOdd\":{}}}",
            first_page, definitions.settings.even_and_odd_headers
        )
    }

    #[wasm_bindgen(js_name = setFirstPageVariant)]
    pub fn set_first_page_variant(
        &mut self,
        enabled: bool,
        page: u32,
    ) -> Result<EditResult, JsValue> {
        let (_, section) = self
            .running_section(page)
            .ok_or_else(|| to_js("the document has no section".to_string()))?;
        self.apply_action_as(
            crate::docs::command::sections::set_title_page(section, enabled),
            HistoryKind::Edit,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = setEvenOddVariant)]
    pub fn set_even_odd_variant(&mut self, enabled: bool) -> Result<EditResult, JsValue> {
        self.apply_action_as(
            crate::docs::command::sections::set_even_and_odd(enabled),
            HistoryKind::Edit,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(getter, js_name = trackRevisions)]
    #[must_use]
    pub fn track_revisions(&self) -> bool {
        self.document.definitions().settings.track_changes
    }

    #[wasm_bindgen(js_name = setTrackRevisions)]
    pub fn set_track_revisions(
        &mut self,
        enabled: bool,
        node: &str,
        offset: u32,
    ) -> Result<EditResult, JsValue> {
        self.set_track_revisions_inner(enabled, node, offset)
            .map_err(to_js)
    }

    fn set_track_revisions_inner(
        &mut self,
        enabled: bool,
        node: &str,
        offset: u32,
    ) -> Result<EditResult, String> {
        let anchor = if node.is_empty() {
            self.document.id()
        } else {
            node_id_msg(node)?
        };
        let caret = Pos::new(anchor, offset);
        if self.track_revisions() == enabled {
            return Ok(EditResult {
                node: caret.node.to_string(),
                offset,
                revision: self.revision,
                page_count: self.page_count(),
                dirty: Vec::new(),
                paste_loss: Vec::new(),
                placed_object: String::new(),
                anchor: None,
            });
        }
        self.apply_action_caret_as(
            vec![Operation::SetTrackRevisions { enabled }],
            caret,
            HistoryKind::TrackChanges,
        )
    }

    #[wasm_bindgen(js_name = documentProtection)]
    #[must_use]
    pub fn document_protection(&self) -> String {
        let Some(protection) = &self.document.definitions().settings.document_protection else {
            return "{\"edit\":null,\"enforcement\":false,\"formatting\":false,\"password\":false}"
                .to_owned();
        };
        format!(
            "{{\"edit\":\"{}\",\"enforcement\":{},\"formatting\":{},\"password\":{}}}",
            protection_token(protection.edit),
            protection.enforcement,
            protection.formatting,
            protection.password.is_some()
        )
    }

    #[wasm_bindgen(js_name = setDocumentProtection)]
    pub fn set_document_protection(
        &mut self,
        edit: Option<String>,
        enforcement: bool,
        formatting: bool,
    ) -> Result<EditResult, JsValue> {
        self.set_document_protection_inner(edit.as_deref(), enforcement, formatting)
            .map_err(to_js)
    }

    fn set_document_protection_inner(
        &mut self,
        edit: Option<&str>,
        enforcement: bool,
        formatting: bool,
    ) -> Result<EditResult, String> {
        let protection = match edit {
            None => None,
            Some(token) => Some(DocumentProtection {
                edit: protection_edit(token).ok_or_else(|| {
                    crate::docs::edit::refusal::marked(
                        "document.protection-unknown-level",
                        &format!("\u{201c}{token}\u{201d} isn't an editing restriction."),
                    )
                })?,
                enforcement,
                formatting,
                password: None,
            }),
        };
        self.apply_action_as(
            vec![Operation::SetDocumentProtection { protection }],
            HistoryKind::DocumentProperties,
        )
    }

    #[wasm_bindgen(js_name = createRunningContent)]
    pub fn create_running_content(
        &mut self,
        region: &str,
        page: u32,
    ) -> Result<EditResult, JsValue> {
        self.create_running_content_inner(region, page)
            .map_err(to_js)
    }

    fn create_running_content_inner(
        &mut self,
        region: &str,
        page: u32,
    ) -> Result<EditResult, String> {
        let region = running_region(region)
            .ok_or_else(|| "region must be \"header\" or \"footer\"".to_string())?;
        let (index, section) = self
            .running_section(page)
            .ok_or_else(|| "the document has no section".to_string())?;
        let kind = self.running_kind_for_page(page, index);
        if self
            .running_blocks_of(region, page)
            .and_then(first_pos_of_blocks)
            .is_some()
        {
            return Err(format!(
                "page {page} already has a {region_name} to edit",
                region_name = match region {
                    RunningRegion::Header => "header",
                    RunningRegion::Footer => "footer",
                }
            ));
        }
        let ids = &mut self.edit_ids;
        let lowered = crate::docs::command::sections::create_running_content(
            section,
            region,
            kind,
            &mut || ids.next_id().ok(),
        )?;
        self.apply_action_caret_as(lowered.operations, lowered.caret, HistoryKind::Edit)
    }

    #[wasm_bindgen(js_name = insertEndnote)]
    pub fn insert_endnote(&mut self, node: &str, offset: u32) -> Result<EditResult, JsValue> {
        self.insert_note(NoteKind::Endnote, node, offset)
    }

    #[wasm_bindgen(js_name = bookmarkPosition)]
    #[must_use]
    pub fn bookmark_position(&self, name: &str) -> String {
        resolve_bookmark(&self.document, name)
            .map(|position| format!("{}\t{}", position.node, position.offset))
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = bookmarkEntries)]
    #[must_use]
    pub fn bookmark_entries(&self) -> Vec<String> {
        self.document
            .definitions()
            .bookmarks
            .iter()
            .map(|(id, bookmark)| format!("{}\t{}", id.node_id(), bookmark.name))
            .collect()
    }

    #[wasm_bindgen(js_name = fieldRangeEntries)]
    #[must_use]
    pub fn field_range_entries(&self) -> Vec<String> {
        self.document
            .definitions()
            .field_ranges
            .iter()
            .map(|(id, range)| format!("{}\t{}", id.node_id(), range.instruction))
            .collect()
    }

    #[wasm_bindgen(js_name = fieldRangeSpans)]
    #[must_use]
    pub fn field_range_spans(&self) -> Vec<String> {
        let mut covered: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        for blocks in surface_block_lists(&self.document) {
            let mut open: Vec<NodeId> = Vec::new();
            visit_paragraphs(blocks, &mut |paragraph| {
                let mut ended: Vec<NodeId> = Vec::new();
                for inline in &paragraph.inlines {
                    match inline {
                        InlineNode::FieldRangeStart(marker) => {
                            open.push(marker.field.node_id());
                        }
                        InlineNode::FieldRangeEnd(marker) => {
                            ended.push(marker.field.node_id());
                        }
                        _ => {}
                    }
                }
                for field in open.iter().chain(&ended) {
                    let entry = covered.entry(*field).or_default();
                    if entry.last() != Some(paragraph.id).as_ref() {
                        entry.push(paragraph.id);
                    }
                }
                open.retain(|field| !ended.contains(field));
            });
        }
        self.document
            .definitions()
            .field_ranges
            .iter()
            .map(|(id, range)| {
                let nodes = covered
                    .get(&id.node_id())
                    .map(|nodes| {
                        nodes
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();
                format!("{}\t{}\t{}", id.node_id(), range.instruction, nodes)
            })
            .collect()
    }

    #[wasm_bindgen(js_name = createBookmark)]
    pub fn create_bookmark(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        name: String,
    ) -> Result<EditResult, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let ids = &mut self.edit_ids;
        let ops = crate::docs::command::links::create_bookmark(name, start, end, &mut || {
            ids.next_id().ok()
        })
        .map_err(to_js)?;
        self.apply_action(ops).map_err(to_js)
    }

    #[wasm_bindgen(js_name = renameBookmark)]
    pub fn rename_bookmark(&mut self, id: &str, name: String) -> Result<EditResult, JsValue> {
        let bookmark = BookmarkId::new(node_id(id)?);
        self.apply_action_caret_as(
            crate::docs::command::links::rename_bookmark(bookmark, name),
            Pos::new(self.document.id(), 0),
            HistoryKind::BookmarkChange,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteBookmark)]
    pub fn delete_bookmark(&mut self, id: &str) -> Result<EditResult, JsValue> {
        let bookmark = BookmarkId::new(node_id(id)?);
        self.apply_action_caret_as(
            crate::docs::command::links::delete_bookmark(bookmark),
            Pos::new(self.document.id(), 0),
            HistoryKind::BookmarkChange,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertField)]
    pub fn insert_field(
        &mut self,
        node: &str,
        offset: u32,
        kind: &str,
        result_text: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let ids = &mut self.edit_ids;
        let ops = crate::docs::command::fields::insert_field(
            Pos::new(nid, offset),
            kind,
            result_text.unwrap_or_default(),
            &mut || ids.next_id().ok(),
        )
        .map_err(to_js)?;
        self.apply_action(ops).map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertLineBreak)]
    pub fn insert_line_break(&mut self, node: &str, offset: u32) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let ids = &mut self.edit_ids;
        let ops = crate::docs::command::breaks::insert_break(
            &self.document,
            Pos::new(nid, offset),
            BreakKind::Line,
            &mut || ids.next_id().ok(),
        )
        .map_err(to_js)?;
        self.apply_action_as(ops, HistoryKind::LineBreak)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertTab)]
    pub fn insert_tab(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Result<EditResult, JsValue> {
        self.insert_tab_inner(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)
    }

    fn insert_tab_inner(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Result<EditResult, String> {
        let (start, end) = self.order_endpoints(start_node, start_offset, end_node, end_offset)?;
        let (mut ops, start) = self.selection_delete_plan(start, end)?;
        let (mut insert, caret) = self.plain_text_ops(start, "\t")?;
        ops.append(&mut insert);
        self.apply_action_caret_as(ops, caret, HistoryKind::Typing)
    }

    #[wasm_bindgen(js_name = insertBreak)]
    pub fn insert_break(
        &mut self,
        node: &str,
        offset: u32,
        kind: &str,
    ) -> Result<EditResult, JsValue> {
        self.insert_break_inner(node, offset, kind).map_err(to_js)
    }

    fn insert_break_inner(
        &mut self,
        node: &str,
        offset: u32,
        kind: &str,
    ) -> Result<EditResult, String> {
        let nid = NodeId::from_str(node).map_err(|_| format!("invalid node id: {node}"))?;
        let (kind, history) = match kind {
            "page" => (BreakKind::Page, HistoryKind::PageBreak),
            "column" => (BreakKind::Column, HistoryKind::ColumnBreak),
            other => return Err(format!("unsupported break kind: {other}")),
        };
        let ids = &mut self.edit_ids;
        let ops = crate::docs::command::breaks::insert_break(
            &self.document,
            Pos::new(nid, offset),
            kind,
            &mut || ids.next_id().ok(),
        )?;
        self.apply_action_as(ops, history)
    }

    #[wasm_bindgen(js_name = insertSectionBreak)]
    pub fn insert_section_break(
        &mut self,
        node: &str,
        offset: u32,
        start: &str,
    ) -> Result<EditResult, JsValue> {
        self.insert_section_break_inner(node, offset, start)
            .map_err(to_js)
    }

    fn insert_section_break_inner(
        &mut self,
        node: &str,
        offset: u32,
        start: &str,
    ) -> Result<EditResult, String> {
        let nid = NodeId::from_str(node).map_err(|_| format!("invalid node id: {node}"))?;
        let start = match start {
            "nextPage" => SectionType::NextPage,
            "continuous" => SectionType::Continuous,
            "evenPage" => SectionType::EvenPage,
            "oddPage" => SectionType::OddPage,
            other => return Err(format!("unsupported section break: {other}")),
        };
        let ids = &mut self.edit_ids;
        let lowered = crate::docs::command::breaks::section_break(
            &self.document,
            Pos::new(nid, offset),
            start,
            &mut || ids.next_id().ok(),
        )?;
        self.apply_action_caret_as(lowered.operations, lowered.caret, HistoryKind::SectionBreak)
    }

    #[wasm_bindgen(js_name = deleteBackward)]
    pub fn delete_backward(&mut self, node: &str, offset: u32) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        if offset == 0 {
            let paras = self.ordered_paragraphs_by_surface();
            let idx = paras.iter().position(|(id, _, _)| *id == nid);
            return match idx {
                Some(i) if i > 0 && paras[i - 1].2 == paras[i].2 => self
                    .apply_action_as(
                        vec![Operation::JoinParagraphs {
                            first: paras[i - 1].0,
                            second: nid,
                            properties: None,
                        }],
                        HistoryKind::Delete,
                    )
                    .map_err(to_js),
                _ => Err(to_js("at document start".into())),
            };
        }
        let text = self.paragraph_text(nid);
        let prev = prev_char_boundary(&text, offset as usize) as u32;
        self.apply(Operation::DeleteText {
            range: EditRange {
                start: Pos::new(nid, prev),
                end: Pos::new(nid, offset),
            },
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteForward)]
    pub fn delete_forward(&mut self, node: &str, offset: u32) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let text = self.paragraph_text(nid);
        if offset as usize >= text.len() {
            let paras = self.ordered_paragraphs_by_surface();
            let idx = paras.iter().position(|(id, _, _)| *id == nid);
            return match idx {
                Some(i) if i + 1 < paras.len() && paras[i + 1].2 == paras[i].2 => self
                    .apply_action_as(
                        vec![Operation::JoinParagraphs {
                            first: nid,
                            second: paras[i + 1].0,
                            properties: None,
                        }],
                        HistoryKind::Delete,
                    )
                    .map_err(to_js),
                _ => Err(to_js("at document end".into())),
            };
        }
        let next = next_char_boundary(&text, offset as usize) as u32;
        self.apply(Operation::DeleteText {
            range: EditRange {
                start: Pos::new(nid, offset),
                end: Pos::new(nid, next),
            },
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteWordBackward)]
    pub fn delete_word_backward(&mut self, node: &str, offset: u32) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        if offset == 0 {
            return self.delete_backward(node, offset);
        }
        let text = self.paragraph_text(nid);
        let end = (offset as usize).min(text.len());
        let start = prev_word_boundary(&text, end).unwrap_or(0);
        if start == end {
            return Err(to_js("nothing to delete".into()));
        }
        self.apply(Operation::DeleteText {
            range: EditRange {
                start: Pos::new(nid, start as u32),
                end: Pos::new(nid, end as u32),
            },
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteWordForward)]
    pub fn delete_word_forward(&mut self, node: &str, offset: u32) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let text = self.paragraph_text(nid);
        let start = (offset as usize).min(text.len());
        if start == text.len() {
            return self.delete_forward(node, offset);
        }
        let end = next_word_boundary(&text, start).unwrap_or(text.len());
        if start == end {
            return Err(to_js("nothing to delete".into()));
        }
        self.apply(Operation::DeleteText {
            range: EditRange {
                start: Pos::new(nid, start as u32),
                end: Pos::new(nid, end as u32),
            },
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteSelection)]
    pub fn delete_selection(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Result<EditResult, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let (ops, start) = self.selection_delete_plan(start, end).map_err(to_js)?;
        if ops.is_empty() {
            return Err(to_js("empty selection".into()));
        }
        self.apply_action_caret_as(ops, start, HistoryKind::Delete)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = replaceSelection)]
    pub fn replace_selection(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        text: String,
    ) -> Result<EditResult, JsValue> {
        self.replace_selection_as(
            start_node,
            start_offset,
            end_node,
            end_offset,
            text,
            HistoryKind::Replace,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = autoCorrect)]
    pub fn auto_correct(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        text: String,
    ) -> Result<EditResult, JsValue> {
        self.replace_selection_as(
            start_node,
            start_offset,
            end_node,
            end_offset,
            text,
            HistoryKind::AutoCorrect,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = autoFormatHyperlink)]
    pub fn auto_format_hyperlink(
        &mut self,
        node: &str,
        start: u32,
        end: u32,
        target: String,
    ) -> Result<EditResult, JsValue> {
        let node = node_id(node)?;
        let ids = &mut self.edit_ids;
        let ops = crate::docs::command::links::set_hyperlink(
            node,
            start,
            end,
            &target,
            None,
            &mut || ids.next_id().ok(),
        )
        .map_err(to_js)?;
        self.apply_action_as(ops, HistoryKind::AutoFormat)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = replaceRanges)]
    pub fn replace_ranges(
        &mut self,
        start_nodes: Vec<String>,
        start_offsets: Vec<u32>,
        end_nodes: Vec<String>,
        end_offsets: Vec<u32>,
        text: String,
    ) -> Result<EditResult, JsValue> {
        let n = start_nodes.len();
        if start_offsets.len() != n || end_nodes.len() != n || end_offsets.len() != n {
            return Err(to_js("replaceRanges: mismatched range arrays".into()));
        }
        if n == 0 {
            return Err(to_js("nothing to do".into()));
        }
        let mut ops = Vec::new();
        for i in 0..n {
            let (start, _end) = self
                .order_endpoints(
                    &start_nodes[i],
                    start_offsets[i],
                    &end_nodes[i],
                    end_offsets[i],
                )
                .map_err(to_js)?;
            ops.extend(
                self.selection_delete_ops(
                    &start_nodes[i],
                    start_offsets[i],
                    &end_nodes[i],
                    end_offsets[i],
                )
                .map_err(to_js)?,
            );
            if !text.is_empty() {
                ops.push(Operation::InsertText {
                    at: start,
                    text: text.clone(),
                });
            }
        }
        if ops.is_empty() {
            return Err(to_js("nothing to do".into()));
        }
        self.apply_action_as(ops, HistoryKind::Replace)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertPlainTextAs)]
    #[allow(clippy::too_many_arguments)]
    pub fn insert_plain_text_as(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        text: String,
        action_kind: &str,
    ) -> Result<EditResult, JsValue> {
        let kind = match action_kind {
            "paste" => HistoryKind::Paste,
            "paragraphBreak" => HistoryKind::ParagraphBreak,
            "typing" => HistoryKind::Typing,
            _ => return Err(to_js("unknown plain-text action kind".into())),
        };
        self.insert_plain_text_action(start_node, start_offset, end_node, end_offset, text, kind)
    }

    fn insert_plain_text_action(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        text: String,
        kind: HistoryKind,
    ) -> Result<EditResult, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let (mut ops, start) = self.selection_delete_plan(start, end).map_err(to_js)?;
        let (mut insert_ops, caret) = self.plain_text_ops(start, &text).map_err(to_js)?;
        if kind == HistoryKind::ParagraphBreak
            && let Some((unchecked, install)) = self.unchecked_followup(start)
            && let Some(new_id) = insert_ops.iter().rev().find_map(|op| match op {
                Operation::SplitParagraph { new_id, .. } => Some(*new_id),
                _ => None,
            })
        {
            let mut install = install;
            ops.append(&mut install);
            insert_ops.push(Operation::SetParagraphProperties {
                node: new_id,
                properties: Box::new(unchecked),
            });
        }
        ops.append(&mut insert_ops);
        if ops.is_empty() {
            return Err(to_js("nothing to insert".into()));
        }
        self.apply_action_caret_as(ops, caret, kind).map_err(to_js)
    }

    #[wasm_bindgen(js_name = typeText)]
    pub fn type_text(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        text: String,
        session: u32,
    ) -> Result<EditResult, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let (mut ops, start) = self.selection_delete_plan(start, end).map_err(to_js)?;
        let (mut insert_ops, caret) = self.plain_text_ops(start, &text).map_err(to_js)?;
        ops.append(&mut insert_ops);
        if ops.is_empty() {
            return Err(to_js("nothing to type".into()));
        }
        let one_line = !text.contains('\r') && !text.contains('\n');
        self.apply_typing_action(ops, caret, start, session, start == end, one_line)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = moveCaret)]
    pub fn move_caret(
        &self,
        node: &str,
        offset: u32,
        dir: &str,
        goal_x: Option<i32>,
    ) -> Result<Caret, JsValue> {
        let nid = node_id(node)?;
        let pos = self.moved_caret(nid, offset, dir, goal_x.map(Twip));
        Ok(Caret {
            node: pos.0.to_string(),
            offset: pos.1,
        })
    }

    #[wasm_bindgen(js_name = selectionEdge)]
    pub fn selection_edge(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        toward_end: bool,
    ) -> Result<Caret, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let pos = if toward_end { end } else { start };
        Ok(Caret {
            node: pos.node.to_string(),
            offset: pos.offset,
        })
    }

    #[wasm_bindgen(js_name = paragraphLength)]
    #[must_use]
    pub fn paragraph_length(&self, node: &str) -> u32 {
        NodeId::from_str(node).map_or(0, |nid| self.paragraph_text(nid).len() as u32)
    }

    #[wasm_bindgen(js_name = firstPosition)]
    #[must_use]
    pub fn first_position(&self) -> Caret {
        self.body_edge(false)
    }

    #[wasm_bindgen(js_name = lastPosition)]
    #[must_use]
    pub fn last_position(&self) -> Caret {
        self.body_edge(true)
    }

    #[wasm_bindgen(js_name = cellTextRange)]
    #[must_use]
    pub fn cell_text_range(&self, node: &str) -> CellTextRange {
        let Ok(nid) = NodeId::from_str(node) else {
            return CellTextRange::none();
        };
        let Some(cell) = surface_block_lists(&self.document)
            .into_iter()
            .find_map(|blocks| innermost_cell_containing(blocks, nid))
        else {
            return CellTextRange::none();
        };
        if blocks_contain_text_box_story(&cell.blocks) {
            return CellTextRange::none();
        }
        let mut paragraphs = Vec::new();
        collect_cell_flow_text(&cell.blocks, &mut paragraphs);
        let (Some((start, _)), Some((end, end_len))) = (paragraphs.first(), paragraphs.last())
        else {
            return CellTextRange::none();
        };
        CellTextRange::new(*start, *end, *end_len)
    }

    #[wasm_bindgen(js_name = wordAt)]
    #[must_use]
    pub fn word_at(&self, node: &str, offset: u32) -> Vec<u32> {
        let Ok(nid) = NodeId::from_str(node) else {
            return Vec::new();
        };
        let text = self.paragraph_text(nid);
        word_bounds(&text, offset as usize)
            .map(|(s, e)| vec![s as u32, e as u32])
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = formatText)]
    #[allow(clippy::too_many_arguments)]
    pub fn format_text(
        &mut self,
        node: &str,
        start: u32,
        end: u32,
        bold: Option<bool>,
        italic: Option<bool>,
        underline: Option<bool>,
        strike: Option<bool>,
    ) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        self.apply(Operation::FormatText {
            range: EditRange {
                start: Pos::new(nid, start),
                end: Pos::new(nid, end),
            },
            delta: FormatDelta {
                bold,
                italic,
                underline,
                strike,
                ..FormatDelta::default()
            },
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = clearFormatting)]
    pub fn clear_formatting(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Result<EditResult, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        self.apply_action(crate::docs::command::format::clear_ranges(
            &self.selection_subranges(start, end),
        ))
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = caretFormat)]
    #[must_use]
    pub fn caret_format(&self, node: &str, offset: u32) -> Format {
        let Ok(nid) = NodeId::from_str(node) else {
            return Format::default();
        };
        effective_caret_run_properties(&self.document, nid, offset)
            .map_or_else(Format::default, |properties| {
                format_from_effective_runs(&[properties])
            })
    }

    #[wasm_bindgen(js_name = typeStyledText)]
    #[allow(clippy::too_many_arguments)]
    pub fn type_styled_text(
        &mut self,
        node: &str,
        offset: u32,
        text: String,
        bold: Option<bool>,
        italic: Option<bool>,
        underline: Option<bool>,
        strike: Option<bool>,
        size_half_points: Option<u32>,
        color: Option<String>,
        highlight: Option<String>,
        vert_align: Option<String>,
        font: Option<String>,
        session: u32,
    ) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        self.styled_text_action(
            nid,
            offset,
            text,
            bold,
            italic,
            underline,
            strike,
            size_half_points,
            color,
            highlight,
            vert_align,
            font,
            None,
            None,
            Some(session),
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = typeStyledTextWithUnderline)]
    #[allow(clippy::too_many_arguments)]
    pub fn type_styled_text_with_underline(
        &mut self,
        node: &str,
        offset: u32,
        text: String,
        bold: Option<bool>,
        italic: Option<bool>,
        underline: Option<bool>,
        strike: Option<bool>,
        size_half_points: Option<u32>,
        color: Option<String>,
        highlight: Option<String>,
        vert_align: Option<String>,
        font: Option<String>,
        session: u32,
        underline_style: Option<String>,
        underline_color: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        self.styled_text_action(
            nid,
            offset,
            text,
            bold,
            italic,
            underline,
            strike,
            size_half_points,
            color,
            highlight,
            vert_align,
            font,
            underline_style,
            underline_color,
            Some(session),
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = formatSelection)]
    #[allow(clippy::too_many_arguments)]
    pub fn format_selection(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        bold: Option<bool>,
        italic: Option<bool>,
        underline: Option<bool>,
        strike: Option<bool>,
    ) -> Result<EditResult, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let delta = FormatDelta {
            bold,
            italic,
            underline,
            strike,
            ..FormatDelta::default()
        };
        let ops = crate::docs::command::format::format_ranges(
            &self.selection_subranges(start, end),
            &delta,
        );
        if ops.is_empty() {
            return Err(to_js("empty selection".into()));
        }
        self.apply_action(ops).map_err(to_js)
    }

    #[wasm_bindgen(js_name = selectionFormat)]
    #[must_use]
    pub fn selection_format(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Format {
        let Ok((start, end)) = self.order_endpoints(start_node, start_offset, end_node, end_offset)
        else {
            return Format::default();
        };
        let subs = self.selection_subranges(start, end);
        if subs.is_empty() {
            return Format::default();
        }
        let mut properties = Vec::new();
        for (node, s, e) in subs {
            properties.extend(effective_run_properties_in_range(
                &self.document,
                node,
                s,
                e,
            ));
        }
        format_from_effective_runs(&properties)
    }

    #[wasm_bindgen(js_name = setTextColor)]
    #[allow(clippy::too_many_arguments)]
    pub fn set_text_color(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        r: u8,
        g: u8,
        b: u8,
    ) -> Result<EditResult, JsValue> {
        self.apply_run_format(
            start_node,
            start_offset,
            end_node,
            end_offset,
            FormatDelta {
                color: Some(RgbColor { r, g, b }),
                ..FormatDelta::default()
            },
        )
    }

    #[wasm_bindgen(js_name = setUnderlineStyle)]
    pub fn set_underline_style(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        style: &str,
    ) -> Result<EditResult, JsValue> {
        let (underline, underline_style, underline_color) = if style == "none" {
            (Some(false), Some(None), Some(None))
        } else {
            let parsed = parse_underline_style(style).map_err(to_js)?;
            (Some(true), Some(parsed), None)
        };
        self.apply_run_format(
            start_node,
            start_offset,
            end_node,
            end_offset,
            FormatDelta {
                underline,
                underline_style,
                underline_color,
                ..FormatDelta::default()
            },
        )
    }

    #[wasm_bindgen(js_name = setUnderlineColor)]
    pub fn set_underline_color(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        color: &str,
    ) -> Result<EditResult, JsValue> {
        let (underline, color) = if color.is_empty() || color.eq_ignore_ascii_case("auto") {
            (None, None)
        } else {
            let color = parse_hex_color(color)
                .ok_or_else(|| to_js(format!("invalid underline color: {color}")))?;
            (Some(true), Some(color))
        };
        self.apply_run_format(
            start_node,
            start_offset,
            end_node,
            end_offset,
            FormatDelta {
                underline,
                underline_color: Some(color),
                ..FormatDelta::default()
            },
        )
    }

    #[wasm_bindgen(js_name = setHighlight)]
    pub fn set_highlight(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        name: &str,
    ) -> Result<EditResult, JsValue> {
        self.apply_run_format(
            start_node,
            start_offset,
            end_node,
            end_offset,
            FormatDelta {
                highlight: Some(parse_highlight(name)),
                ..FormatDelta::default()
            },
        )
    }

    #[wasm_bindgen(js_name = setFontSize)]
    pub fn set_font_size(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        points: f32,
    ) -> Result<EditResult, JsValue> {
        let half_points = crate::docs::command::format::half_points(points).map_err(to_js)?;
        self.apply_run_format(
            start_node,
            start_offset,
            end_node,
            end_offset,
            FormatDelta {
                size_half_points: Some(half_points),
                ..FormatDelta::default()
            },
        )
    }

    #[wasm_bindgen(js_name = setVertAlign)]
    pub fn set_vert_align(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        which: &str,
    ) -> Result<EditResult, JsValue> {
        let value = match which {
            "super" => VerticalAlignment::Superscript,
            "sub" => VerticalAlignment::Subscript,
            _ => VerticalAlignment::Baseline,
        };
        self.apply_run_format(
            start_node,
            start_offset,
            end_node,
            end_offset,
            FormatDelta {
                vertical_alignment: Some(value),
                ..FormatDelta::default()
            },
        )
    }

    #[wasm_bindgen(js_name = setAlignment)]
    pub fn set_alignment(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        align: &str,
    ) -> Result<EditResult, JsValue> {
        let change = crate::docs::command::paragraph::ParagraphChange::Alignment(
            crate::docs::command::paragraph::alignment(align),
        );
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            change.apply(p);
        })
    }

    #[wasm_bindgen(js_name = setLineSpacing)]
    pub fn set_line_spacing(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        percent: u16,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            crate::docs::command::paragraph::ParagraphChange::LineSpacingMultiple(percent).apply(p);
        })
    }

    #[wasm_bindgen(js_name = setLineSpacingExact)]
    pub fn set_line_spacing_exact(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        twips: i32,
        at_least: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            crate::docs::command::paragraph::ParagraphChange::LineSpacingFixed { twips, at_least }
                .apply(p);
        })
    }

    #[wasm_bindgen(js_name = setSpaceBefore)]
    pub fn set_space_before(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        twips: i32,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            crate::docs::command::paragraph::ParagraphChange::SpaceBefore(twips).apply(p);
        })
    }

    #[wasm_bindgen(js_name = setSpaceAfter)]
    pub fn set_space_after(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        twips: i32,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            crate::docs::command::paragraph::ParagraphChange::SpaceAfter(twips).apply(p);
        })
    }

    #[wasm_bindgen(js_name = adjustIndent)]
    pub fn adjust_indent(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        delta_twips: i32,
    ) -> Result<EditResult, JsValue> {
        self.adjust_indent_inner(start_node, start_offset, end_node, end_offset, delta_twips)
    }

    #[wasm_bindgen(js_name = setLeftIndent)]
    pub fn set_left_indent(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        twips: i32,
    ) -> Result<EditResult, JsValue> {
        self.apply_indent_props(start_node, start_offset, end_node, end_offset, move |p| {
            crate::docs::command::paragraph::ParagraphChange::StartIndent(twips).apply(p);
        })
    }

    #[wasm_bindgen(js_name = setRightIndent)]
    pub fn set_right_indent(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        twips: i32,
    ) -> Result<EditResult, JsValue> {
        self.apply_indent_props(start_node, start_offset, end_node, end_offset, move |p| {
            crate::docs::command::paragraph::ParagraphChange::EndIndent(twips).apply(p);
        })
    }

    #[wasm_bindgen(js_name = setFirstLineIndent)]
    pub fn set_first_line_indent(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        twips: i32,
    ) -> Result<EditResult, JsValue> {
        self.apply_indent_props(start_node, start_offset, end_node, end_offset, move |p| {
            crate::docs::command::paragraph::ParagraphChange::FirstLineIndent(twips).apply(p);
        })
    }

    #[wasm_bindgen(js_name = toggleList)]
    pub fn toggle_list(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        kind: &str,
    ) -> Result<EditResult, JsValue> {
        if kind == "numbered" {
            return self.toggle_numbered_list(start_node, start_offset, end_node, end_offset);
        }
        let checklist = kind == "checklist";
        let (instance, install) = if checklist {
            self.ensure_checklist(false).map_err(to_js)?
        } else {
            self.ensure_list(kind == "numbered").map_err(to_js)?
        };
        let (start, _end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let current = self.effective_numbering(start.node);
        let already = if checklist {
            current.is_some_and(|n| self.checklist_state_of_instance(n.instance).is_some())
        } else {
            current.is_some_and(|n| {
                n.instance == instance
                    || (self.checklist_state_of_instance(n.instance).is_none()
                        && !self.numbering_ordered(&n))
            })
        };
        let target = (!already).then_some(NumberingRef { instance, level: 0 });
        let styled = self.styles_supplying_numbering();
        self.apply_paragraph_props_after(
            install,
            start_node,
            start_offset,
            end_node,
            end_offset,
            HistoryKind::ListFormatting,
            move |p| set_list_numbering(p, target, &styled),
        )
    }

    #[wasm_bindgen(js_name = toggleChecklistItem)]
    pub fn toggle_checklist_item(&mut self, node: &str) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let reference = self
            .effective_numbering(nid)
            .ok_or_else(|| to_js("not a list item".into()))?;
        let checked = self
            .checklist_state_of_instance(reference.instance)
            .ok_or_else(|| to_js("not a checklist item".into()))?;
        let level = reference.level;
        let (instance, install) = self.ensure_checklist(!checked).map_err(to_js)?;
        self.apply_paragraph_props_after(
            install,
            node,
            0,
            node,
            0,
            HistoryKind::ListFormatting,
            move |p| {
                p.numbering = Some(NumberingRef { instance, level });
            },
        )
    }

    fn find_form_checkbox(&self, node: NodeId) -> Option<(NodeId, SdtCheckbox)> {
        let mut found = None;
        visit_paragraphs_in(&self.document, &mut |paragraph| {
            if found.is_none() {
                found = find_checkbox_containing(&paragraph.inlines, node);
            }
        });
        found
    }

    fn paragraph_containing_inline_deep(&self, node: NodeId) -> Option<NodeId> {
        let mut found = None;
        visit_paragraphs_in(&self.document, &mut |paragraph| {
            if found.is_none() && paragraph_holds_group_child(paragraph, node) {
                found = Some(paragraph.id);
            }
        });
        found
    }

    fn paragraph_containing_inline(&self, node: NodeId) -> Option<NodeId> {
        let mut found = None;
        visit_paragraphs_in(&self.document, &mut |paragraph| {
            if found.is_none() && inlines_contain_node(&paragraph.inlines, node) {
                found = Some(paragraph.id);
            }
        });
        found
    }

    #[wasm_bindgen(js_name = formCheckboxAt)]
    #[must_use]
    pub fn form_checkbox_at(&self, node: &str, offset: u32) -> Option<String> {
        let nid = NodeId::from_str(node).ok()?;
        let (sdt, _) = self.find_form_checkbox_at(nid, offset)?;
        Some(sdt.to_string())
    }

    fn find_form_checkbox_at(&self, node: NodeId, offset: u32) -> Option<(NodeId, SdtCheckbox)> {
        let paragraph = find_paragraph_any(&self.document, node)?;
        checkbox_at_offset(&paragraph.inlines, offset, &mut 0)
    }

    #[wasm_bindgen(js_name = toggleFormCheckbox)]
    pub fn toggle_form_checkbox(&mut self, node: &str) -> Result<EditResult, JsValue> {
        self.toggle_form_checkbox_inner(node).map_err(to_js)
    }

    fn toggle_form_checkbox_inner(&mut self, node: &str) -> Result<EditResult, String> {
        let nid = NodeId::from_str(node).map_err(|_| "invalid node id".to_owned())?;
        let (sdt_id, checkbox) = self
            .find_form_checkbox(nid)
            .ok_or_else(|| "not a form checkbox".to_owned())?;
        let paragraph = self
            .paragraph_containing_inline(sdt_id)
            .ok_or_else(|| "the checkbox has no paragraph".to_owned())?;
        let want = !checkbox.checked;
        let source = find_paragraph_any(&self.document, paragraph)
            .ok_or_else(|| "the checkbox has no paragraph".to_owned())?;
        let mut inlines = source.inlines.clone();
        if !toggle_checkbox_in_inlines(&mut inlines, sdt_id, want) {
            return Err("not a form checkbox".to_owned());
        }
        let caret = Pos {
            node: paragraph,
            offset: 0,
        };
        self.apply_form_action(
            vec![Operation::SetInlines {
                node: paragraph,
                inlines,
            }],
            caret,
            HistoryKind::Formatting,
        )
    }

    fn apply_form_action(
        &mut self,
        ops: Vec<Operation>,
        caret: Pos,
        kind: HistoryKind,
    ) -> Result<EditResult, String> {
        self.editing_a_form_field = true;
        let applied = self.apply_action_caret_as(ops, caret, kind);
        self.editing_a_form_field = false;
        applied
    }

    #[wasm_bindgen(js_name = checklistMarkers)]
    #[must_use]
    pub fn checklist_markers(&self) -> String {
        let mut checked_by_node = std::collections::HashMap::new();
        let mut items = Vec::new();
        collect_checklist_paragraphs_all(&self.document, self, &mut items);
        for (node, checked) in items {
            checked_by_node.insert(node, checked);
        }
        let mut out = Vec::new();
        for (page, rect, node) in self.painted_snapshot().marker_rects() {
            let Some(&checked) = checked_by_node.get(&node) else {
                continue;
            };
            out.push(ChecklistMarkerJson {
                node: node.to_string(),
                page,
                x: rect.origin.x.raw(),
                y: rect.origin.y.raw(),
                w: rect.size.width.raw(),
                h: rect.size.height.raw(),
                checked,
            });
        }
        serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string())
    }

    #[wasm_bindgen(js_name = adjustListLevel)]
    pub fn adjust_list_level(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        delta: i32,
    ) -> Result<EditResult, JsValue> {
        self.adjust_list_level_inner(start_node, start_offset, end_node, end_offset, delta)
    }

    #[wasm_bindgen(js_name = restartList)]
    pub fn restart_list(&mut self, node: &str) -> Result<EditResult, JsValue> {
        self.set_list_numbering_value(node, 1)
    }

    #[wasm_bindgen(js_name = setListNumberingValue)]
    pub fn set_list_numbering_value(
        &mut self,
        node: &str,
        value: u16,
    ) -> Result<EditResult, JsValue> {
        if !(1..=32767).contains(&value) {
            return Err(to_js(
                "list.start-out-of-range: Choose a value from 1 to 32767.".into(),
            ));
        }
        let start_node = node_id(node)?;
        let ordered: Vec<NodeId> = self
            .ordered_paragraphs()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let ids = &mut self.edit_ids;
        let ops = crate::docs::command::lists::restart(
            &self.document,
            &ordered,
            start_node,
            value,
            &mut || ids.next_id().ok(),
        )
        .map_err(to_js)?;
        self.apply_action_caret_as(ops, Pos::new(start_node, 0), HistoryKind::ListFormatting)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = continueList)]
    pub fn continue_list(&mut self, node: &str) -> Result<EditResult, JsValue> {
        let start_node = node_id(node)?;
        self.continue_list_inner(start_node).map_err(to_js)
    }

    #[wasm_bindgen(js_name = canContinueList)]
    #[must_use]
    pub fn can_continue_list(&self, node: &str) -> bool {
        let Ok(start_node) = NodeId::from_str(node) else {
            return false;
        };
        let Some(current) =
            paragraph_properties(&self.document, start_node).and_then(|p| p.numbering)
        else {
            return false;
        };
        if self.list_format(current.instance) == Some(NumberFormat::Bullet) {
            return false;
        }
        let by_id = ParagraphIndex::build(&self.document);
        let ordered = self.ordered_paragraphs();
        let Some(index) = ordered.iter().position(|(id, _)| *id == start_node) else {
            return false;
        };
        for (id, _) in ordered[..index].iter().rev() {
            let Some(numbering) = by_id.properties(*id).and_then(|p| p.numbering) else {
                continue;
            };
            if self.list_format(numbering.instance) == Some(NumberFormat::Bullet)
                || numbering.level != current.level
            {
                continue;
            }
            return numbering.instance != current.instance;
        }
        false
    }

    #[wasm_bindgen(js_name = listStyleAt)]
    #[must_use]
    pub fn list_style_at(&self, node: &str) -> String {
        let Ok(nid) = NodeId::from_str(node) else {
            return String::new();
        };
        let Some(reference) = self.effective_numbering(nid) else {
            return String::new();
        };
        if self
            .checklist_state_of_instance(reference.instance)
            .is_some()
        {
            "checklist".to_string()
        } else if Some(reference.instance) == self.numbered_list {
            "numbered".to_string()
        } else if Some(reference.instance) == self.bullet_list {
            "bullet".to_string()
        } else {
            self.list_format(reference.instance)
                .map_or_else(String::new, |f| {
                    if matches!(f, NumberFormat::Bullet) {
                        "bullet".to_string()
                    } else {
                        "numbered".to_string()
                    }
                })
        }
    }

    #[wasm_bindgen(js_name = listFormatAt)]
    #[must_use]
    pub fn list_format_at(&self, node: &str) -> String {
        let Ok(nid) = NodeId::from_str(node) else {
            return String::new();
        };
        let Some(reference) = self.effective_numbering(nid) else {
            return String::new();
        };
        let resolver = self.document.definitions().numbering_resolver();
        let Some(level) = resolver.level(reference) else {
            return String::new();
        };
        match &level.num_fmt {
            Some(NumberFormat::Bullet) => {
                let glyph = level.lvl_text.as_deref().unwrap_or("").trim();
                format!("bullet:{glyph}")
            }
            Some(other) => number_format_token(other).to_string(),
            None => String::new(),
        }
    }

    #[wasm_bindgen(js_name = setListFormat)]
    pub fn set_list_format(&mut self, node: &str, spec: &str) -> Result<EditResult, JsValue> {
        self.edit_list_definition(node, |definition, level| {
            let target = definition
                .levels
                .iter_mut()
                .find(|l| l.level == level)
                .ok_or_else(|| "numbering level not found".to_owned())?;
            apply_marker_spec(target, spec)
        })
    }

    #[wasm_bindgen(js_name = listSettings)]
    pub fn list_settings(&self, node: &str) -> String {
        let Some(reference) = NodeId::from_str(node)
            .ok()
            .and_then(|id| paragraph_properties(&self.document, id))
            .and_then(|p| p.numbering)
        else {
            return "null".into();
        };
        let resolver = self.document.definitions().numbering_resolver();
        let Some(level) = resolver.level(reference) else {
            return "null".into();
        };
        let indentation = level
            .paragraph_properties
            .as_ref()
            .and_then(|p| p.indentation);
        let text_indent = indentation.and_then(|i| i.start_twips).unwrap_or(0);
        let aligned_at = text_indent - indentation.and_then(|i| i.hanging_twips).unwrap_or(0);
        let start = resolver
            .instance(reference.instance)
            .and_then(|i| i.overrides.iter().find(|o| o.level == reference.level))
            .and_then(|o| o.start)
            .unwrap_or(level.start);
        serde_json::json!({ "level": reference.level, "format": self.list_format_at(node),
            "text": level.lvl_text, "start": start, "alignedAt": aligned_at,
            "textIndent": text_indent, "suffix": match level.suff {
                Some(LevelSuffix::Space) => "space", Some(LevelSuffix::Nothing) => "nothing", _ => "tab",
            }}).to_string()
    }

    #[wasm_bindgen(js_name = setListSettings)]
    pub fn set_list_settings(&mut self, node: &str, json: &str) -> Result<EditResult, JsValue> {
        let payload: ListSettingsJson =
            serde_json::from_str(json).map_err(|e| to_js(format!("invalid list settings: {e}")))?;
        if payload.level > 8
            || !(1..=32767).contains(&payload.start)
            || !(-31680..=31680).contains(&payload.aligned_at)
            || !(-31680..=31680).contains(&payload.text_indent)
            || !(-31680..=31680).contains(&(payload.text_indent - payload.aligned_at))
            || payload.text.len() > 255
        {
            return Err(to_js(
                "list.settings-out-of-range: List settings exceed supported bounds.".into(),
            ));
        }
        let suffix = match payload.suffix.as_str() {
            "tab" => LevelSuffix::Tab,
            "space" => LevelSuffix::Space,
            "nothing" => LevelSuffix::Nothing,
            _ => {
                return Err(to_js(
                    "list.invalid-suffix: Choose tab, space or nothing.".into(),
                ));
            }
        };
        self.edit_list_definition(node, |definition, current| {
            let level = definition
                .levels
                .iter_mut()
                .find(|l| l.level == current)
                .ok_or_else(|| "numbering level not found".to_owned())?;
            apply_marker_spec(level, &payload.format)?;
            level.start = payload.start;
            level.lvl_text = Some(payload.text);
            level.suff = Some(suffix);
            let paragraph = level
                .paragraph_properties
                .get_or_insert_with(ParagraphProperties::default);
            let mut indentation = paragraph.indentation.unwrap_or(Indentation {
                start_twips: None,
                end_twips: None,
                first_line_twips: None,
                hanging_twips: None,
            });
            indentation.start_twips = Some(payload.text_indent);
            indentation.hanging_twips = Some(payload.text_indent - payload.aligned_at);
            indentation.first_line_twips = None;
            paragraph.indentation = Some(indentation);
            Ok(())
        })
    }

    #[wasm_bindgen(js_name = setMultilevelList)]
    pub fn set_multilevel_list(&mut self, node: &str, preset: &str) -> Result<EditResult, JsValue> {
        if !matches!(preset, "decimal" | "outline" | "bullet") {
            return Err(to_js(
                "list.unknown-preset: Choose a supported multilevel scheme.".into(),
            ));
        }
        self.edit_list_definition(node, |definition, _| {
            definition.multi_level_type = Some(crate::docs::model::v1::MultiLevelType::Multilevel);
            definition.levels = (0..9)
                .map(|index| {
                    let mut level = if preset == "decimal" {
                        crate::docs::command::lists::legal_level(index)
                    } else {
                        crate::docs::command::lists::level(preset != "bullet", index)
                    };
                    if preset == "outline" {
                        apply_marker_spec(
                            &mut level,
                            ["decimal", "lowerLetter", "lowerRoman"][usize::from(index) % 3],
                        )?;
                    }
                    Ok(level)
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(())
        })
    }

    #[wasm_bindgen(js_name = setListPictureBullet)]
    pub fn set_list_picture_bullet(
        &mut self,
        node: &str,
        bytes: Vec<u8>,
        width_twips: i32,
        height_twips: i32,
        mime: &str,
    ) -> Result<EditResult, JsValue> {
        use crate::docs::model::v1::{MediaId, MediaReference, PictureBullet};
        if bytes.is_empty()
            || bytes.len() > 16 * 1024 * 1024
            || !(1..=31680).contains(&width_twips)
            || !(1..=31680).contains(&height_twips)
        {
            return Err(to_js("list.picture-bounds: Choose a picture up to 16 MiB with dimensions from 1 to 31680 twips.".into()));
        }
        let Some((media_type, ext)) = image_part_type(mime) else {
            return Err(to_js(
                "list.picture-type: Choose a supported image type.".into(),
            ));
        };
        let seq = self
            .edit_ids
            .next_id()
            .map_err(|_| to_js("id space exhausted".into()))?;
        let media = MediaId::new(seq);
        let part_name = format!("word/media/editor-bullet-{seq}.{ext}");
        let op = Operation::SetMediaReference {
            id: media,
            reference: Some(Box::new(MediaReference {
                relationship_id: format!("rIdEditorBullet{seq}"),
                media_type: media_type.to_owned(),
                part_name: part_name.clone(),
            })),
        };
        let result = self.edit_list_definition_after(node, vec![op], |definition, current| {
            let level = definition
                .levels
                .iter_mut()
                .find(|l| l.level == current)
                .ok_or_else(|| "numbering level not found".to_owned())?;
            level.num_fmt = Some(NumberFormat::Bullet);
            level.lvl_text = Some(String::new());
            level.picture_bullet = Some(PictureBullet {
                media,
                width: width_twips,
                height: height_twips,
            });
            Ok(())
        });
        if result.is_ok() {
            self.resources.insert(part_name, bytes);
        }
        result
    }

    fn edit_list_definition(
        &mut self,
        node: &str,
        edit: impl FnOnce(&mut AbstractNumbering, u8) -> Result<(), String>,
    ) -> Result<EditResult, JsValue> {
        self.edit_list_definition_after(node, Vec::new(), edit)
    }

    fn edit_list_definition_after(
        &mut self,
        node: &str,
        prefix: Vec<Operation>,
        edit: impl FnOnce(&mut AbstractNumbering, u8) -> Result<(), String>,
    ) -> Result<EditResult, JsValue> {
        let start_node = node_id(node)?;
        let Some(current) = self.effective_numbering(start_node) else {
            return Err(to_js(
                refused!(
                    "list.format-not-list",
                    "List formatting applies to a list item."
                )
                .into(),
            ));
        };
        let level = current.level;

        let abstract_ref = self
            .document
            .definitions()
            .numbering
            .get(&current.instance)
            .ok_or_else(|| to_js("numbering definition not found".into()))?
            .abstract_ref;
        let mut abstract_def = self
            .document
            .definitions()
            .abstract_numbering
            .get(&abstract_ref)
            .ok_or_else(|| to_js("abstract numbering not found".into()))?
            .clone();
        let resolver = self.document.definitions().numbering_resolver();
        let instance = resolver
            .instance(current.instance)
            .ok_or_else(|| to_js("numbering definition not found".into()))?;
        abstract_def.levels = (0..9)
            .filter_map(|index| {
                let mut effective = resolver
                    .level(NumberingRef {
                        instance: current.instance,
                        level: index,
                    })?
                    .clone();
                if let Some(start) = instance
                    .overrides
                    .iter()
                    .find(|o| o.level == index)
                    .and_then(|o| o.start)
                {
                    effective.start = start;
                }
                Some(effective)
            })
            .collect();
        abstract_def.num_style_link = None;
        abstract_def.style_link = None;
        edit(&mut abstract_def, level).map_err(to_js)?;

        let exhausted = || to_js("id space exhausted".into());
        let new_abstract =
            AbstractNumberingId::new(self.edit_ids.next_id().map_err(|_| exhausted())?);
        let new_instance =
            NumberingInstanceId::new(self.edit_ids.next_id().map_err(|_| exhausted())?);
        let install = [
            Operation::SetAbstractNumbering {
                id: new_abstract,
                definition: Some(Box::new(abstract_def)),
            },
            Operation::SetNumberingInstance {
                id: new_instance,
                instance: Some(Box::new(NumberingInstance {
                    abstract_ref: new_abstract,
                    overrides: Vec::new(),
                })),
            },
        ];

        let by_id = ParagraphIndex::build(&self.document);
        let ordered = self.ordered_paragraphs();
        let Some(index) = ordered.iter().position(|(id, _)| *id == start_node) else {
            return Err(to_js("paragraph not found".into()));
        };
        let mut run: Vec<NodeId> = vec![start_node];
        for (id, _) in ordered[..index].iter().rev() {
            match by_id.properties(*id).and_then(|p| p.numbering) {
                Some(n) if n.instance == current.instance => run.push(*id),
                _ => break,
            }
        }
        for (id, _) in ordered.iter().skip(index + 1) {
            match by_id.properties(*id).and_then(|p| p.numbering) {
                Some(n) if n.instance == current.instance => run.push(*id),
                _ => break,
            }
        }
        let mut ops = Vec::with_capacity(run.len());
        for id in run {
            let Some(properties) = by_id.properties(id) else {
                continue;
            };
            let Some(numbering) = properties.numbering else {
                continue;
            };
            let mut next = properties.clone();
            next.numbering = Some(NumberingRef {
                instance: new_instance,
                level: numbering.level,
            });
            ops.push(Operation::SetParagraphProperties {
                node: id,
                properties: Box::new(next),
            });
        }
        if ops.is_empty() {
            return Err(to_js(
                refused!(
                    "list.reformat-none",
                    "This selection has no list items to reformat."
                )
                .into(),
            ));
        }
        let ops = prefix.into_iter().chain(install).chain(ops).collect();
        self.apply_action_caret_as(ops, Pos::new(start_node, 0), HistoryKind::ListFormatting)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertRow)]
    pub fn insert_row(&mut self, node: &str, below: bool) -> Result<EditResult, JsValue> {
        self.insert_row_inner(node, below).map_err(to_js)
    }

    fn insert_row_inner(&mut self, node: &str, below: bool) -> Result<EditResult, String> {
        let nid = node_id_msg(node)?;
        let (table, index, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let original = find_table(&self.document, table)
            .ok_or_else(|| "table not found".to_owned())?
            .clone();
        let ids = &mut self.edit_ids;
        let edit =
            crate::docs::command::table::insert_row(&original, index as usize, below, &mut || {
                ids.next_id().ok()
            })?;
        let caret = first_paragraph_of_row(&edit.table.rows[edit.row])
            .map_or(Pos::new(nid, 0), |p| Pos::new(p, 0));
        self.apply_action_caret_as(edit.operations, caret, HistoryKind::TableStructure)
    }

    #[wasm_bindgen(js_name = deleteRow)]
    pub fn delete_row(&mut self, node: &str) -> Result<EditResult, JsValue> {
        self.delete_row_inner(node).map_err(to_js)
    }

    fn delete_row_inner(&mut self, node: &str) -> Result<EditResult, String> {
        let nid = node_id_msg(node)?;
        let (table, index, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let original = find_table(&self.document, table)
            .ok_or_else(|| "table not found".to_owned())?
            .clone();
        let edit = crate::docs::command::table::delete_row(&original, index as usize)?;
        let caret = first_paragraph_of_row(&edit.table.rows[edit.row])
            .map_or_else(|| Pos::new(nid, 0), |p| Pos::new(p, 0));
        self.apply_action_caret_as(edit.operations, caret, HistoryKind::TableStructure)
    }

    #[wasm_bindgen(js_name = insertColumn)]
    pub fn insert_column(&mut self, node: &str, after: bool) -> Result<EditResult, JsValue> {
        self.insert_column_inner(node, after).map_err(to_js)
    }

    fn insert_column_inner(&mut self, node: &str, after: bool) -> Result<EditResult, String> {
        let nid = node_id_msg(node)?;
        let (table, row_index, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let (_, cell_index) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let original = find_table(&self.document, table)
            .ok_or_else(|| "table not found".to_owned())?
            .clone();
        let ids = &mut self.edit_ids;
        let edit = crate::docs::command::table::insert_column_beside(
            &original,
            row_index as usize,
            cell_index as usize,
            after,
            &mut || ids.next_id().ok(),
        )?;
        let caret = edit.caret.map_or(Pos::new(nid, 0), |p| Pos::new(p, 0));
        self.apply_action_caret_as(edit.operations, caret, HistoryKind::TableStructure)
    }

    #[wasm_bindgen(js_name = deleteColumn)]
    pub fn delete_column(&mut self, node: &str) -> Result<EditResult, JsValue> {
        self.delete_column_inner(node).map_err(to_js)
    }

    fn delete_column_inner(&mut self, node: &str) -> Result<EditResult, String> {
        let nid = node_id_msg(node)?;
        let (table, row_index, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let (_, cell_index) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let original = find_table(&self.document, table)
            .ok_or_else(|| "table not found".to_owned())?
            .clone();
        let edit = crate::docs::command::table::delete_column_of_cell(
            &original,
            row_index as usize,
            cell_index as usize,
        )?;
        let caret = edit
            .caret
            .map_or_else(|| Pos::new(nid, 0), |p| Pos::new(p, 0));
        self.apply_action_caret_as(edit.operations, caret, HistoryKind::TableStructure)
    }

    #[wasm_bindgen(js_name = deleteTable)]
    pub fn delete_table(&mut self, node: &str) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let (table, _, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let caret = self
            .first_body_paragraph()
            .map_or_else(|| Pos::new(self.document.id(), 0), |p| Pos::new(p, 0));
        self.apply_action_caret(crate::docs::command::table::delete_table(table), caret)
            .map_err(to_js)
    }

    fn first_body_paragraph(&self) -> Option<NodeId> {
        self.document.body().iter().find_map(|b| match b {
            BlockNode::Paragraph(p) => Some(p.id),
            _ => None,
        })
    }

    #[wasm_bindgen(js_name = listLevelAt)]
    #[must_use]
    pub fn list_level_at(&self, node: &str) -> i32 {
        let Ok(nid) = NodeId::from_str(node) else {
            return -1;
        };
        self.effective_numbering(nid)
            .map_or(-1, |reference| i32::from(reference.level))
    }

    #[wasm_bindgen(js_name = insertTable)]
    pub fn insert_table(
        &mut self,
        node: &str,
        rows: u32,
        cols: u32,
    ) -> Result<EditResult, JsValue> {
        self.insert_table_inner(node, rows, cols).map_err(to_js)
    }

    pub(crate) fn insert_table_inner(
        &mut self,
        node: &str,
        rows: u32,
        cols: u32,
    ) -> Result<EditResult, String> {
        let nid = node_id_msg(node)?;
        let (container, index, content_width) = self.table_insertion_point(nid);
        let ids = &mut self.edit_ids;
        let edit = crate::docs::command::table::insert_table_in(
            container,
            index,
            rows,
            cols,
            content_width,
            &mut || ids.next_id().ok(),
        )?;
        let caret = edit
            .caret
            .map_or_else(|| Pos::new(nid, 0), |p| Pos::new(p, 0));
        self.apply_action_caret(edit.operations, caret)
    }

    #[wasm_bindgen(js_name = inTable)]
    #[must_use]
    pub fn in_table(&self, node: &str) -> bool {
        NodeId::from_str(node)
            .ok()
            .is_some_and(|nid| locate_table_row(&self.document, nid).is_some())
    }

    #[wasm_bindgen(js_name = tableInfo)]
    #[must_use]
    pub fn table_info(&self, node: &str) -> TableInfo {
        let Ok(nid) = NodeId::from_str(node) else {
            return TableInfo::none();
        };
        let Some((table, row, _)) = locate_table_row(&self.document, nid) else {
            return TableInfo::none();
        };
        let Some((_, col)) = locate_table_cell(&self.document, nid) else {
            return TableInfo::none();
        };
        let Some(t) = find_table(&self.document, table) else {
            return TableInfo::none();
        };
        let merge = cell_merge(t, row as usize, col as usize);
        TableInfo {
            found: true,
            table: table.to_string(),
            row,
            column: col,
            rows: t.rows.len() as u32,
            columns: table_column_count(t) as u32,
            regular: table_is_regular(t),
            merged: merge.is_some_and(|m| m.merged),
            grid_column: merge.map_or(col, |m| m.grid_column),
            resizable_column_boundaries: (0..table_column_count(t).saturating_sub(1) as u32)
                .collect(),
            header_row: t
                .rows
                .get(row as usize)
                .is_some_and(|r| r.properties.header),
            column_width_twips: active_column_width(
                t,
                merge.map_or(col, |m| m.grid_column) as usize,
            )
            .unwrap_or(-1),
            table_width_twips: t
                .properties
                .width
                .and_then(|width| width.dxa_twips())
                .unwrap_or(-1),
            table_indent_twips: t.properties.indent_twips.unwrap_or(0),
            fixed_layout: t.properties.layout == Some(TableLayout::Fixed),
            row_height_twips: t
                .rows
                .get(row as usize)
                .and_then(|r| r.properties.height.value_twips)
                .map_or(-1, |v| v as i32),
            row_height_rule: t
                .rows
                .get(row as usize)
                .and_then(|r| r.properties.height.rule)
                .map_or_else(String::new, height_rule_name),
            cell_margin_twips: uniform_margins(t.properties.cell_margins).unwrap_or(-1),
            cell_spacing_twips: t.properties.cell_spacing_twips.unwrap_or(-1),
            alignment: match t.properties.alignment {
                Some(Alignment::Center) => "center",
                Some(Alignment::End) => "right",
                _ => "left",
            }
            .to_owned(),
            caption: t.properties.caption.clone().unwrap_or_default(),
            description: t.properties.description.clone().unwrap_or_default(),
        }
    }

    #[wasm_bindgen(js_name = applyTableProperties)]
    pub fn apply_table_properties(
        &mut self,
        node: &str,
        properties_json: &str,
    ) -> Result<EditResult, JsValue> {
        let patch: TablePropertiesPatch = serde_json::from_str(properties_json)
            .map_err(|err| to_js(format!("invalid table properties: {err}")))?;
        if patch.is_empty() {
            return Err(to_js("no table property changes".into()));
        }

        let nid = node_id(node)?;
        let (table, row, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let (_, column) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let mut replacement = find_table(&self.document, table)
            .ok_or_else(|| to_js("table not found".into()))?
            .clone();

        if let Some(alignment) = patch.alignment.as_deref() {
            replacement.properties.alignment = Some(match alignment {
                "left" | "start" => Alignment::Start,
                "center" => Alignment::Center,
                "right" | "end" => Alignment::End,
                _ => {
                    return Err(to_js(
                        "table alignment must be left, center, or right".into(),
                    ));
                }
            });
        }
        if let Some(width) = patch.table_width_twips {
            ensure_optional_twips("table width", width)?;
            replacement.properties.width = (width >= 0).then(|| TableWidth::dxa(width));
        }
        if let Some(indent) = patch.table_indent_twips {
            ensure_signed_twips("table indent", indent)?;
            replacement.properties.indent_twips = Some(indent);
        }
        if let Some(fixed) = patch.fixed_layout {
            replacement.properties.layout = Some(if fixed {
                TableLayout::Fixed
            } else {
                TableLayout::Autofit
            });
        }
        if let Some(margin) = patch.cell_margin_twips {
            ensure_optional_twips("cell margin", margin)?;
            replacement.properties.cell_margins = if margin < 0 {
                CellMargins::default()
            } else {
                CellMargins {
                    top_twips: Some(margin),
                    start_twips: Some(margin),
                    bottom_twips: Some(margin),
                    end_twips: Some(margin),
                }
            };
        }
        if let Some(spacing) = patch.cell_spacing_twips {
            ensure_optional_twips("cell spacing", spacing)?;
            replacement.properties.cell_spacing_twips = (spacing >= 0).then_some(spacing);
        }
        if let Some(caption) = patch.caption {
            replacement.properties.caption = normalize_table_metadata("caption", caption)?;
        }
        if let Some(description) = patch.description {
            replacement.properties.description =
                normalize_table_metadata("description", description)?;
        }

        let active_row = replacement
            .rows
            .get_mut(row as usize)
            .ok_or_else(|| to_js("row is outside the table".into()))?;
        if let Some(header) = patch.header_row {
            active_row.properties.header = header;
        }
        if let Some(rule) = patch.row_height_rule.as_deref() {
            let height = patch.row_height_twips.unwrap_or(-1);
            active_row.properties.height = match rule {
                "auto" => RowHeight::default(),
                "atLeast" | "at_least" => RowHeight {
                    value_twips: Some(required_twips("row height", height)? as u32),
                    rule: Some(HeightRule::AtLeast),
                },
                "exact" => RowHeight {
                    value_twips: Some(required_twips("row height", height)? as u32),
                    rule: Some(HeightRule::Exact),
                },
                _ => {
                    return Err(to_js(
                        "row height rule must be auto, atLeast, or exact".into(),
                    ));
                }
            };
        } else if patch.row_height_twips.is_some() {
            return Err(to_js(
                refused!(
                    "table.row-height-rule-required",
                    "Choose a row height rule (At least, or Exactly) before setting the height."
                )
                .into(),
            ));
        }

        if let Some(width) = patch.column_width_twips {
            ensure_optional_twips("column width", width)?;
            let column = grid_column_of(&replacement, row as usize, column as usize);
            if column >= TableGridMap::build(&replacement).column_count() {
                return Err(to_js("column is outside the table".into()));
            }
            set_grid_column_width(&mut replacement, column, (width >= 0).then_some(width));
        }

        self.apply_action(vec![Operation::ReplaceTable {
            table,
            replacement: Box::new(replacement),
        }])
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = distributeTableColumns)]
    pub fn distribute_table_columns(&mut self, node: &str) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let (table, _) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let mut replacement = find_table(&self.document, table)
            .ok_or_else(|| to_js("table not found".into()))?
            .clone();
        let columns = table_column_count(&replacement);
        if columns < 2 {
            return Err(to_js(
                "column distribution requires at least two columns".into(),
            ));
        }
        let widths = replacement
            .grid
            .iter()
            .take(columns)
            .map(|column| column.width_twips)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                to_js(refused!(
                "table.distribute-columns-no-widths",
                "This table has no column widths to share out yet. Set a column width first, or \
                 switch it to a fixed layout."
            ).into())
            })?;
        let total = widths.iter().map(|width| i64::from(*width)).sum::<i64>();
        let distributed = distribute_twips(total, columns)?;
        replacement
            .grid
            .resize(columns, GridColumn { width_twips: None });
        for (column, width) in distributed.iter().enumerate() {
            replacement.grid[column].width_twips = Some(*width);
        }
        crate::docs::edit::table_structure::sync_cell_widths(&mut replacement);
        self.apply_action_as(
            vec![Operation::ReplaceTable {
                table,
                replacement: Box::new(replacement),
            }],
            HistoryKind::TableResize,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = distributeTableRows)]
    pub fn distribute_table_rows(&mut self, node: &str) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let (table, _, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let mut replacement = find_table(&self.document, table)
            .ok_or_else(|| to_js("table not found".into()))?
            .clone();
        let rows = replacement.rows.len();
        if rows < 2 {
            return Err(to_js(
                refused!(
                    "table.distribute-rows-too-few",
                    "Distribute rows evenly needs at least two rows."
                )
                .into(),
            ));
        }
        let rule = replacement.rows[0]
            .properties
            .height
            .rule
            .filter(|rule| matches!(rule, HeightRule::AtLeast | HeightRule::Exact))
            .ok_or_else(|| {
                to_js(
                    refused!(
                        "table.distribute-rows-no-heights",
                        "These rows have no set height to share out. Give a row a height first."
                    )
                    .into(),
                )
            })?;
        let heights = replacement
            .rows
            .iter()
            .map(|row| {
                let height = row.properties.height;
                if height.rule != Some(rule) {
                    return Err(to_js(
                        "all rows must use the same explicit height rule".into(),
                    ));
                }
                height
                    .value_twips
                    .filter(|value| *value > 0)
                    .map(i64::from)
                    .ok_or_else(|| {
                        to_js(refused!(
                        "table.distribute-rows-no-heights",
                        "These rows have no set height to share out. Give a row a height first."
                    ).into())
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let total = heights.iter().sum::<i64>();
        let distributed = distribute_twips(total, rows)?;
        for (row, height) in replacement.rows.iter_mut().zip(distributed) {
            row.properties.height = RowHeight {
                value_twips: Some(height as u32),
                rule: Some(rule),
            };
        }
        self.apply_action_as(
            vec![Operation::ReplaceTable {
                table,
                replacement: Box::new(replacement),
            }],
            HistoryKind::TableResize,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = moveTableRow)]
    pub fn move_table_row(
        &mut self,
        node: &str,
        from: u32,
        to: u32,
    ) -> Result<EditResult, JsValue> {
        self.move_table_row_inner(node, from, to).map_err(to_js)
    }

    fn move_table_row_inner(
        &mut self,
        node: &str,
        from: u32,
        to: u32,
    ) -> Result<EditResult, String> {
        let nid = NodeId::from_str(node).map_err(|_| "invalid node id".to_owned())?;
        let (table, _, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let original = find_table(&self.document, table)
            .ok_or_else(|| "table not found".to_owned())?
            .clone();
        let count = original.rows.len();
        let (from, to) = ordered_move_indices("row", from, to, count)?;
        let bands = crate::docs::edit::table_structure::row_bands(&original);
        let target = crate::docs::edit::table_structure::band_target(&bands, from, to)?;
        let (replacement, _) =
            crate::docs::edit::table_structure::move_row_band(&original, from, target)?;
        if replacement == original {
            return Err("the rows are already there".to_owned());
        }

        self.apply_action_as(
            vec![Operation::ReplaceTable {
                table,
                replacement: Box::new(replacement),
            }],
            HistoryKind::TableStructure,
        )
    }

    #[wasm_bindgen(js_name = moveTableColumn)]
    pub fn move_table_column(
        &mut self,
        node: &str,
        from: u32,
        to: u32,
    ) -> Result<EditResult, JsValue> {
        self.move_table_column_inner(node, from, to).map_err(to_js)
    }

    fn move_table_column_inner(
        &mut self,
        node: &str,
        from: u32,
        to: u32,
    ) -> Result<EditResult, String> {
        let nid = NodeId::from_str(node).map_err(|_| "invalid node id".to_owned())?;
        let (table, _) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let original = find_table(&self.document, table)
            .ok_or_else(|| "table not found".to_owned())?
            .clone();
        let columns = TableGridMap::build(&original).column_count();
        let (from, to) = ordered_move_indices("column", from, to, columns)?;
        let bands = crate::docs::edit::table_structure::column_bands(&original);
        let target = crate::docs::edit::table_structure::band_target(&bands, from, to)?;
        let (replacement, _) =
            crate::docs::edit::table_structure::move_column_band(&original, from, target)?;
        if replacement == original {
            return Err("the columns are already there".to_owned());
        }

        self.apply_action_as(
            vec![Operation::ReplaceTable {
                table,
                replacement: Box::new(replacement),
            }],
            HistoryKind::TableStructure,
        )
    }

    #[wasm_bindgen(js_name = setTableRowHeight)]
    pub fn set_table_row_height(
        &mut self,
        node: &str,
        height_twips: i32,
        rule: &str,
    ) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let (table, row, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let mut replacement = find_table(&self.document, table)
            .ok_or_else(|| to_js("table not found".into()))?
            .clone();
        let height = match rule {
            "exact" => RowHeight {
                value_twips: Some(height_twips.clamp(0, 31_680) as u32),
                rule: Some(HeightRule::Exact),
            },
            "atLeast" | "at_least" => RowHeight {
                value_twips: Some(height_twips.clamp(0, 31_680) as u32),
                rule: Some(HeightRule::AtLeast),
            },
            _ => RowHeight::default(),
        };
        replacement
            .rows
            .get_mut(row as usize)
            .ok_or_else(|| to_js("row is outside the table".into()))?
            .properties
            .height = height;
        self.apply_action(vec![Operation::ReplaceTable {
            table,
            replacement: Box::new(replacement),
        }])
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = listTableStyles)]
    #[must_use]
    pub fn list_table_styles(&self) -> Vec<String> {
        let mut names = self
            .document
            .definitions()
            .styles
            .iter()
            .map(|(_, style)| style)
            .filter(|style| style.kind == StyleKind::Table && !style.hidden)
            .filter_map(|style| style.name.clone())
            .collect::<Vec<_>>();
        names.sort();
        names.dedup();
        names
    }

    #[wasm_bindgen(js_name = tableStyleAt)]
    #[must_use]
    pub fn table_style_at(&self, node: &str) -> String {
        let Ok(nid) = NodeId::from_str(node) else {
            return String::new();
        };
        let Some((table, _)) = locate_table_cell(&self.document, nid) else {
            return String::new();
        };
        find_table(&self.document, table)
            .and_then(|table| table.properties.style_ref)
            .and_then(|id| self.document.definitions().styles.get(&id))
            .and_then(|style| style.name.clone())
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = applyTableStyle)]
    pub fn apply_table_style(&mut self, node: &str, name: &str) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let (table, _) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let style_ref = if name.is_empty() {
            None
        } else {
            let id = self
                .document
                .definitions()
                .styles
                .iter()
                .find(|(_, style)| {
                    style.kind == StyleKind::Table && style.name.as_deref() == Some(name)
                })
                .map(|(id, _)| *id)
                .ok_or_else(|| {
                    to_js(format!(
                        refused!(
                            "table.style-unknown",
                            "This document has no table style named {0:?}."
                        ),
                        name
                    ))
                })?;
            Some(id)
        };
        let mut properties = find_table(&self.document, table)
            .ok_or_else(|| to_js("table not found".into()))?
            .properties
            .clone();
        properties.style_ref = style_ref;
        self.apply_action(vec![Operation::SetTableProperties {
            table,
            properties: Box::new(properties),
        }])
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = sortTable)]
    pub fn sort_table(
        &mut self,
        node: &str,
        direction: &str,
        column: i32,
    ) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let (table, caret_col) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let mut replacement = find_table(&self.document, table)
            .ok_or_else(|| to_js("table not found".into()))?
            .clone();
        if !table_is_regular(&replacement) {
            return Err(to_js(
                refused!(
                    "table.sort-merged",
                    "Sorting needs a table with no merged cells, because a merged cell belongs to \
                 more than one row. Unmerge them first."
                )
                .into(),
            ));
        }
        let descending = match direction {
            "ascending" | "asc" => false,
            "descending" | "desc" => true,
            _ => {
                return Err(to_js(
                    "sort direction must be ascending or descending".into(),
                ));
            }
        };
        let columns = table_column_count(&replacement);
        let sort_col = if column < 0 {
            caret_col as usize
        } else {
            (column as usize).min(columns.saturating_sub(1))
        };
        let header = replacement
            .rows
            .first()
            .is_some_and(|row| row.properties.header);
        let start = usize::from(header);
        if replacement.rows.len().saturating_sub(start) < 2 {
            return Err(to_js(
                refused!(
                    "table.sort-too-few-rows",
                    "Sorting needs at least two rows below the header row."
                )
                .into(),
            ));
        }
        let mut keyed = replacement.rows.split_off(start);
        for row in &keyed {
            nth_cell_plain_text(row, sort_col).map_err(to_js)?;
        }
        keyed.sort_by(|left, right| {
            let left_key = nth_cell_plain_text(left, sort_col)
                .unwrap_or_default()
                .to_lowercase();
            let right_key = nth_cell_plain_text(right, sort_col)
                .unwrap_or_default()
                .to_lowercase();
            let order = left_key.cmp(&right_key);
            if descending { order.reverse() } else { order }
        });
        replacement.rows.extend(keyed);
        self.apply_action_as(
            vec![Operation::ReplaceTable {
                table,
                replacement: Box::new(replacement),
            }],
            HistoryKind::TableStructure,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = calculateTableFormula)]
    pub fn calculate_table_formula(
        &mut self,
        node: &str,
        formula: &str,
    ) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let (table, row, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let (_, column) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let mut replacement = find_table(&self.document, table)
            .ok_or_else(|| to_js("table not found".into()))?
            .clone();
        if !table_is_regular(&replacement) {
            return Err(to_js(
                refused!(
                    "table.formula-merged",
                    "A table formula needs a table with no merged cells, because a merged cell \
                 belongs to more than one row and column."
                )
                .into(),
            ));
        }
        let (operation, range) = parse_table_formula(formula)?;
        let values = formula_values(&replacement, row as usize, column as usize, &range)?;
        if values.is_empty() {
            return Err(to_js(
                refused!(
                    "table.formula-no-numbers",
                    "The cells this formula covers hold no numbers."
                )
                .into(),
            ));
        }
        let result = match operation.as_str() {
            "SUM" => values.iter().sum::<f64>(),
            "AVERAGE" => values.iter().sum::<f64>() / values.len() as f64,
            "MIN" => values.iter().copied().fold(f64::INFINITY, f64::min),
            "MAX" => values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            _ => {
                return Err(to_js(
                    refused!(
                        "table.formula-unsupported-function",
                        "That formula function is not supported yet."
                    )
                    .into(),
                ));
            }
        };
        let cell = replacement
            .rows
            .get_mut(row as usize)
            .and_then(|r| r.cells.get_mut(column as usize))
            .ok_or_else(|| to_js("formula cell is outside the table".into()))?;
        let paragraph = cell
            .blocks
            .first_mut()
            .and_then(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(paragraph),
                _ => None,
            })
            .ok_or_else(|| {
                to_js(refused!(
                "table.formula-target-not-text",
                "A formula goes in a cell that starts with a paragraph, and this one does not."
            ).into())
            })?;
        let run_id = paragraph
            .inlines
            .iter()
            .find_map(|inline| match inline {
                InlineNode::Run(run) => Some(run.id),
                _ => None,
            })
            .unwrap_or(
                self.edit_ids
                    .next_id()
                    .map_err(|_| to_js("id space exhausted".into()))?,
            );
        paragraph.inlines = vec![InlineNode::Run(Run {
            id: run_id,
            properties: RunProperties::default().into(),
            text: format_number(result),
        })];
        self.apply_action_as(
            vec![Operation::ReplaceTable {
                table,
                replacement: Box::new(replacement),
            }],
            HistoryKind::TableFormatting,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = moveTableCell)]
    pub fn move_table_cell(&self, node: &str, forward: bool) -> Result<Caret, JsValue> {
        let nid = node_id(node)?;
        let (table, row, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let (_, col) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| to_js("caret is not inside a table".into()))?;
        let target = self
            .table_cell_anchor(table, row, col, forward)
            .ok_or_else(|| {
                to_js(
                    refused!(
                        "table.no-adjacent-cell",
                        "There is no next cell in this table."
                    )
                    .into(),
                )
            })?;
        Ok(Caret {
            node: target.to_string(),
            offset: 0,
        })
    }

    #[wasm_bindgen(js_name = cellRect)]
    #[must_use]
    pub fn cell_rect(&self, node: &str) -> Vec<i32> {
        let Ok(nid) = NodeId::from_str(node) else {
            return Vec::new();
        };
        self.painted_snapshot()
            .cell_rect(nid)
            .map(|(page, rect)| flat_rect(page, rect).to_vec())
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = tableChromeOnPage)]
    #[must_use]
    pub fn table_chrome_on_page(&self, page_number: u32) -> String {
        let chrome = self.painted_snapshot().table_chrome_on_page(page_number);
        let tables: Vec<ChromeTableJson> = chrome
            .iter()
            .map(|table| {
                let model = find_table(&self.document, table.table);
                ChromeTableJson {
                    node: table.table.to_string(),
                    regular: model.is_some_and(table_is_regular),
                    draggable_columns: model.map_or_else(Vec::new, draggable_column_boundaries),
                    rows: table.rows,
                    columns: table.columns,
                    x: table.rect.origin.x.raw(),
                    y: table.rect.origin.y.raw(),
                    w: table.rect.size.width.raw(),
                    h: table.rect.size.height.raw(),
                    clear_above: table.clear_above.raw(),
                    clear_before: table.clear_before.raw(),
                    col_edges: table
                        .column_edges
                        .iter()
                        .map(|edge| ChromeEdgeJson {
                            i: edge.index,
                            x: edge.x.raw(),
                            y: edge.y.raw(),
                            w: 0,
                            h: edge.length.raw(),
                            width: edge.extent.raw(),
                            height: 0,
                            outer: edge.outer,
                            anchor: edge.anchor.to_string(),
                        })
                        .collect(),
                    row_edges: table
                        .row_edges
                        .iter()
                        .map(|edge| ChromeEdgeJson {
                            i: edge.index,
                            x: edge.x.raw(),
                            y: edge.y.raw(),
                            w: edge.length.raw(),
                            h: 0,
                            width: 0,
                            height: edge.extent.raw(),
                            outer: edge.outer,
                            anchor: edge.anchor.to_string(),
                        })
                        .collect(),
                }
            })
            .collect();
        serde_json::to_string(&ChromeJson { tables })
            .unwrap_or_else(|_| "{\"tables\":[]}".to_owned())
    }

    #[wasm_bindgen(js_name = moveTableColumnBoundary)]
    pub fn move_table_column_boundary(
        &mut self,
        node: &str,
        boundary: u32,
        delta_twips: i32,
        mode: &str,
    ) -> Result<EditResult, JsValue> {
        self.move_table_column_boundary_inner(node, boundary, delta_twips, mode)
            .map_err(to_js)
    }

    fn move_table_column_boundary_inner(
        &mut self,
        node: &str,
        boundary: u32,
        delta_twips: i32,
        mode: &str,
    ) -> Result<EditResult, String> {
        let nid = node_id_msg(node)?;
        let (table, _) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let mut replacement = find_table(&self.document, table)
            .ok_or_else(|| "table not found".to_owned())?
            .clone();
        let columns = table_column_count(&replacement);
        let col = boundary as usize;
        if col >= columns {
            return Err("column is outside the table".to_owned());
        }
        let painted = self.painted_column_widths(table);
        let width_of = |index: usize| {
            active_column_width(&replacement, index)
                .or_else(|| painted.get(index).copied())
                .unwrap_or(MIN_COLUMN_TWIPS)
        };
        let start = width_of(col);
        let mut delta = start.saturating_add(delta_twips).max(MIN_COLUMN_TWIPS) - start;
        let neighbour = (mode != "table" && col + 1 < columns).then(|| width_of(col + 1));
        if let Some(neighbour_width) = neighbour {
            delta = delta.min(neighbour_width - MIN_COLUMN_TWIPS);
        }
        let mut widths = vec![(col, start + delta)];
        if let Some(neighbour_width) = neighbour {
            widths.push((col + 1, neighbour_width - delta));
        }
        if replacement.grid.len() < columns {
            replacement
                .grid
                .resize(columns, GridColumn { width_twips: None });
        }
        for (index, width) in widths {
            let width = width.clamp(MIN_COLUMN_TWIPS, 31_680);
            if let Some(grid_col) = replacement.grid.get_mut(index) {
                grid_col.width_twips = Some(width);
            }
        }
        crate::docs::edit::table_structure::sync_cell_widths(&mut replacement);
        self.apply_action_as(
            vec![Operation::ReplaceTable {
                table,
                replacement: Box::new(replacement),
            }],
            HistoryKind::TableResize,
        )
    }

    fn painted_column_widths(&self, table: NodeId) -> Vec<i32> {
        let snapshot = self.painted_snapshot();
        for page in &snapshot.layout().pages {
            for chrome in snapshot.table_chrome_on_page(page.number) {
                if chrome.table == table {
                    return chrome
                        .column_edges
                        .iter()
                        .map(|edge| edge.extent.raw())
                        .collect();
                }
            }
        }
        Vec::new()
    }

    fn commit_merge(
        &mut self,
        table: NodeId,
        original: &Table,
        range: &CellRange,
        fallback: NodeId,
    ) -> Result<EditResult, String> {
        if range.is_single_cell() {
            return Err(refused!(
                "table.merge-too-few-cells",
                "Select at least two cells to merge."
            )
            .to_owned());
        }
        debug_assert_eq!(table, original.id, "the range is this table's");
        let rect = crate::docs::edit::table_structure::GridRect {
            first_row: range.first_row(),
            last_row: range.last_row(),
            first_column: range.first_column(),
            last_column: range.last_column(),
        };
        let ids = &mut self.edit_ids;
        let edit = crate::docs::command::table::merge(original, rect, &mut || ids.next_id().ok())?;
        let caret = edit.caret.map_or(Pos::new(fallback, 0), |p| Pos::new(p, 0));
        self.apply_action_caret_as(edit.operations, caret, HistoryKind::TableStructure)
    }

    #[wasm_bindgen(js_name = tableCellRange)]
    #[must_use]
    pub fn table_cell_range(&self, anchor_node: &str, focus_node: &str) -> CellRangeInfo {
        match self.cell_range_of(anchor_node, focus_node) {
            Ok((table, _, range)) => CellRangeInfo::of(table, &range),
            Err(reason) => CellRangeInfo::refused(reason),
        }
    }

    #[wasm_bindgen(js_name = tableCellRangeRects)]
    #[must_use]
    pub fn table_cell_range_rects(&self, anchor_node: &str, focus_node: &str) -> Vec<i32> {
        let Ok((_, table, range)) = self.cell_range_of(anchor_node, focus_node) else {
            return Vec::new();
        };
        let layout = self.painted_snapshot();
        let mut out = Vec::with_capacity(range.cells().len() * 5);
        for anchor in cell_range_anchors(table, &range) {
            if let Some((page, rect)) = layout.cell_rect(anchor) {
                out.extend_from_slice(&flat_rect(page, rect));
            }
        }
        out
    }

    #[wasm_bindgen(js_name = tableCellRangeAnchorNodes)]
    #[must_use]
    pub fn table_cell_range_anchor_nodes(
        &self,
        anchor_node: &str,
        focus_node: &str,
    ) -> Vec<String> {
        let Ok((_, table, range)) = self.cell_range_of(anchor_node, focus_node) else {
            return Vec::new();
        };
        cell_range_anchors(table, &range)
            .into_iter()
            .map(|id| id.to_string())
            .collect()
    }

    #[wasm_bindgen(js_name = tableSelectionAnchorNodes)]
    #[must_use]
    pub fn table_selection_anchor_nodes(&self, node: &str, mode: &str) -> Vec<String> {
        let Ok(nid) = NodeId::from_str(node) else {
            return Vec::new();
        };
        let Some((table, row, _)) = locate_table_row(&self.document, nid) else {
            return Vec::new();
        };
        let Some((_, col)) = locate_table_cell(&self.document, nid) else {
            return Vec::new();
        };
        let Some(t) = find_table(&self.document, table) else {
            return Vec::new();
        };
        table_selection_anchors(t, row as usize, col as usize, mode)
            .into_iter()
            .map(|id| id.to_string())
            .collect()
    }

    #[wasm_bindgen(js_name = mergeTableCellRange)]
    pub fn merge_table_cell_range(
        &mut self,
        anchor_node: &str,
        focus_node: &str,
    ) -> Result<EditResult, JsValue> {
        self.merge_table_cell_range_inner(anchor_node, focus_node)
            .map_err(to_js)
    }

    fn merge_table_cell_range_inner(
        &mut self,
        anchor_node: &str,
        focus_node: &str,
    ) -> Result<EditResult, String> {
        let (table, original, range) = {
            let (table, t, range) = self.cell_range_of(anchor_node, focus_node)?;
            (table, t.clone(), range)
        };
        let fallback = node_id_msg(anchor_node)?;
        self.commit_merge(table, &original, &range, fallback)
    }

    #[wasm_bindgen(js_name = setCellShadingRange)]
    pub fn set_cell_shading_range(
        &mut self,
        anchor_node: &str,
        focus_node: &str,
        r: u8,
        g: u8,
        b: u8,
        clear: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_cell_props_range(anchor_node, focus_node, |p| {
            p.shading.fill = if clear {
                None
            } else {
                Some(RgbColor { r, g, b })
            };
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = setCellVerticalAlignRange)]
    pub fn set_cell_vertical_align_range(
        &mut self,
        anchor_node: &str,
        focus_node: &str,
        align: &str,
    ) -> Result<EditResult, JsValue> {
        let va = crate::docs::command::table::cell_vertical_alignment(align);
        self.apply_cell_props_range(anchor_node, focus_node, move |p| {
            p.vertical_alignment = Some(va);
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = setCellBorderRange)]
    #[allow(clippy::too_many_arguments)]
    pub fn set_cell_border_range(
        &mut self,
        anchor_node: &str,
        focus_node: &str,
        edges: &str,
        r: u8,
        g: u8,
        b: u8,
        size_eighth_points: u32,
        style: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let style = border_style_or_default(style.as_deref()).map_err(to_js)?;
        let edges = edges.to_string();
        self.apply_cell_props_range(anchor_node, focus_node, move |p| {
            set_table_borders_preset(&mut p.borders, &edges, || {
                border_edge(style, r, g, b, size_eighth_points)
            });
        })
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = splitMergedCell)]
    pub fn split_merged_cell(
        &mut self,
        node: &str,
        requested_rows: Option<u32>,
        requested_columns: Option<u32>,
    ) -> Result<EditResult, JsValue> {
        self.split_merged_cell_inner(node, requested_rows, requested_columns)
            .map_err(to_js)
    }

    fn split_merged_cell_inner(
        &mut self,
        node: &str,
        requested_rows: Option<u32>,
        requested_columns: Option<u32>,
    ) -> Result<EditResult, String> {
        let nid = node_id_msg(node)?;
        let (table, row, _) = locate_table_row(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let (_, col) = locate_table_cell(&self.document, nid)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let original = find_table(&self.document, table)
            .ok_or_else(|| "table not found".to_owned())?
            .clone();
        let (rows, columns) = (
            requested_rows.unwrap_or(0) as usize,
            requested_columns.unwrap_or(0) as usize,
        );
        if rows == 0 && columns == 0 {
            let ids = &mut self.edit_ids;
            let edit = crate::docs::command::table::unmerge(
                &original,
                row as usize,
                col as usize,
                &mut || ids.next_id().ok(),
            )?;
            let caret = edit.caret.map_or(Pos::new(nid, 0), |p| Pos::new(p, 0));
            return self.apply_action_caret_as(edit.operations, caret, HistoryKind::TableStructure);
        }
        let (row, col) = TableGridMap::build(&original)
            .anchor_of(row as usize, col as usize)
            .ok_or_else(|| "caret is not inside a table".to_owned())?;
        let replacement =
            split_table_cell_counts(original, row, col, rows, columns, &mut self.edit_ids)?;
        let caret = replacement
            .rows
            .get(row)
            .and_then(|r| r.cells.get(col))
            .and_then(first_paragraph_of_cell)
            .map_or(Pos::new(nid, 0), |p| Pos::new(p, 0));
        self.apply_action_caret_as(
            vec![Operation::ReplaceTable {
                table,
                replacement: Box::new(replacement),
            }],
            caret,
            HistoryKind::TableStructure,
        )
    }

    #[wasm_bindgen(js_name = setTableBorder)]
    #[allow(clippy::too_many_arguments)]
    pub fn set_table_border(
        &mut self,
        node: &str,
        edges: &str,
        r: u8,
        g: u8,
        b: u8,
        size_eighth_points: u32,
        style: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let style = border_style_or_default(style.as_deref()).map_err(to_js)?;
        let nid = node_id(node)?;
        let (table, _cell) =
            locate_cell(&self.document, nid).ok_or_else(|| to_js("not in a table".into()))?;
        let mut props = find_table(&self.document, table)
            .map(|t| t.properties.clone())
            .ok_or_else(|| to_js("table not found".into()))?;
        set_table_borders_preset(&mut props.borders, edges, || {
            border_edge(style, r, g, b, size_eighth_points)
        });
        self.apply_action(vec![Operation::SetTableProperties {
            table,
            properties: Box::new(props),
        }])
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = cellShadingAt)]
    #[must_use]
    pub fn cell_shading_at(&self, node: &str) -> i32 {
        self.cell_props_of(node)
            .and_then(|p| p.shading.fill)
            .map_or(-1, |c| {
                (i32::from(c.r) << 16) | (i32::from(c.g) << 8) | i32::from(c.b)
            })
    }

    #[wasm_bindgen(js_name = cellVerticalAlignAt)]
    #[must_use]
    pub fn cell_vertical_align_at(&self, node: &str) -> String {
        match self.cell_props_of(node) {
            Some(p) => match p.vertical_alignment {
                Some(CellVerticalAlignment::Center) => "center",
                Some(CellVerticalAlignment::Bottom) => "bottom",
                _ => "top",
            }
            .to_string(),
            None => String::new(),
        }
    }

    #[wasm_bindgen(js_name = cellBorderStyle)]
    #[must_use]
    pub fn cell_border_style(&self, node: &str) -> String {
        self.cell_props_of(node)
            .and_then(|p| {
                let bd = &p.borders;
                bd.top
                    .as_ref()
                    .or(bd.bottom.as_ref())
                    .or(bd.start.as_ref())
                    .or(bd.end.as_ref())
                    .map(|edge| border_style_token(&edge.style).unwrap_or("single"))
            })
            .unwrap_or_default()
            .to_owned()
    }

    #[wasm_bindgen(js_name = cellBorderEdges)]
    #[must_use]
    pub fn cell_border_edges(&self, node: &str) -> u8 {
        self.cell_props_of(node).map_or(0, |p| {
            let bd = &p.borders;
            u8::from(bd.top.is_some())
                | (u8::from(bd.bottom.is_some()) << 1)
                | (u8::from(bd.start.is_some()) << 2)
                | (u8::from(bd.end.is_some()) << 3)
        })
    }

    #[wasm_bindgen(js_name = pageRulerGeometry)]
    pub fn page_ruler_geometry(&self, index: u32) -> Result<RulerGeometry, JsValue> {
        self.page_ruler_geometry_inner(index).map_err(to_js)
    }

    fn page_ruler_geometry_inner(&self, index: u32) -> Result<RulerGeometry, String> {
        let total = self.page_count();
        if index >= total {
            return Err(format!("page index {index} out of range (0..{total})"));
        }
        if self.windowed_page_box(index as usize).is_some() {
            return Ok(self.ruler_geometry_of_config());
        }
        let page = self.render_page_of(index)?;
        if self.layout_view.is_reflow() {
            return Ok(RulerGeometry {
                width_twip: page.page_size.width.raw(),
                margin_start_twip: page.content_area.origin.x.raw(),
                margin_end_twip: (page.page_size.width
                    - page.content_area.origin.x
                    - page.content_area.size.width)
                    .raw(),
            });
        }
        let section = page.section;
        Ok(self
            .document
            .definitions()
            .sections
            .iter()
            .find(|candidate| candidate.id == section)
            .map_or_else(
                || self.ruler_geometry_of_config(),
                |s| RulerGeometry {
                    width_twip: s.page_size.width_twips,
                    margin_start_twip: s.page_margins.start_twips,
                    margin_end_twip: s.page_margins.end_twips,
                },
            ))
    }

    fn ruler_geometry_of_config(&self) -> RulerGeometry {
        let c = &self.default_config;
        RulerGeometry {
            width_twip: c.page_size.width.raw(),
            margin_start_twip: c.margin_start.raw(),
            margin_end_twip: c.margin_end.raw(),
        }
    }

    #[wasm_bindgen(js_name = pageSetup)]
    #[must_use]
    pub fn page_setup(&self) -> String {
        let Some(section) = self.document.definitions().sections.first() else {
            return "null".to_string();
        };
        let payload = PageSetupJson {
            section: section.id.node_id().to_string(),
            page_size: section.page_size,
            page_margins: section.page_margins,
            orientation: section.orientation,
            columns: Some(section.columns.clone()),
        };
        serde_json::to_string(&payload).unwrap_or_else(|_| "null".to_string())
    }

    #[wasm_bindgen(js_name = pageSetupSections)]
    #[must_use]
    pub fn page_setup_sections(&self, node: &str) -> String {
        let sections = &self.document.definitions().sections;
        if sections.is_empty() {
            return "null".to_string();
        }
        let current = self.section_of(node);
        let payload = PageSetupSectionsJson {
            current: current.to_string(),
            sections: sections
                .iter()
                .map(|section| PageSetupJson {
                    section: section.id.node_id().to_string(),
                    page_size: section.page_size,
                    page_margins: section.page_margins,
                    orientation: section.orientation,
                    columns: Some(section.columns.clone()),
                })
                .collect(),
        };
        serde_json::to_string(&payload).unwrap_or_else(|_| "null".to_string())
    }

    #[wasm_bindgen(js_name = setPageSetup)]
    pub fn set_page_setup(&mut self, page_setup_json: &str) -> Result<EditResult, JsValue> {
        let payload: PageSetupJson = serde_json::from_str(page_setup_json)
            .map_err(|e| to_js(format!("invalid page setup payload: {e}")))?;
        let section = NodeId::from_str(&payload.section)
            .map(SectionId::new)
            .map_err(|_| to_js("invalid section id".to_string()))?;
        let caret = Pos::new(self.document.id(), 0);
        let ops = crate::docs::command::sections::set_geometry(
            &self.document,
            section,
            payload.page_size,
            payload.page_margins,
            payload.orientation,
            payload.columns,
        );
        self.apply_action_caret(ops, caret).map_err(to_js)
    }

    #[wasm_bindgen(js_name = mirroredMargins)]
    pub fn mirrored_margins(&self) -> bool {
        self.document.definitions().settings.mirror_margins
    }

    #[wasm_bindgen(js_name = setMirroredMargins)]
    pub fn set_mirrored_margins(&mut self, enabled: bool) -> Result<EditResult, JsValue> {
        self.apply_action_caret(
            vec![Operation::SetMirroredMargins { enabled }],
            Pos::new(self.document.id(), 0),
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = pageColor)]
    pub fn page_color(&self) -> String {
        self.document
            .background()
            .map(|c| format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b))
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = setPageColor)]
    pub fn set_page_color(&mut self, color: &str) -> Result<EditResult, JsValue> {
        let color =
            if color.trim().is_empty() {
                None
            } else {
                Some(parse_hex_color(color).ok_or_else(|| {
                    to_js("page.invalid-color: Choose a six-digit RGB color.".into())
                })?)
            };
        self.apply_action_caret(
            vec![Operation::SetDocumentBackground { color }],
            Pos::new(self.document.id(), 0),
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertBlankPage)]
    pub fn insert_blank_page(&mut self, node: &str, offset: u32) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        let ids = &mut self.edit_ids;
        let ops = crate::docs::command::breaks::insert_blank_page(
            &self.document,
            Pos::new(nid, offset),
            &mut || ids.next_id().ok(),
        )
        .map_err(to_js)?;
        self.apply_action_caret_as(ops, Pos::new(nid, offset), HistoryKind::PageBreak)
            .map_err(to_js)
    }

    fn section_of(&self, node: &str) -> NodeId {
        let sections = &self.document.definitions().sections;
        let by_id = ParagraphIndex::build(&self.document);
        let mut at = 0usize;
        for (paragraph, _) in self.ordered_paragraphs() {
            if paragraph.to_string() == node {
                break;
            }
            if let Some(closed) = by_id
                .properties(paragraph)
                .and_then(|properties| properties.section_break)
            {
                at = sections
                    .iter()
                    .position(|candidate| candidate.id == closed)
                    .map_or(at + 1, |found| found + 1);
            }
        }
        sections
            .get(at)
            .or_else(|| sections.last())
            .map_or_else(|| self.document.id(), |section| section.id.node_id())
    }

    fn paragraph_suppresses_line_numbers(&self, node: &str) -> bool {
        let cascade = StyleCascade::new(self.document.definitions());
        NodeId::from_str(node)
            .ok()
            .and_then(|nid| paragraph_properties(&self.document, nid))
            .is_some_and(|direct| {
                cascade
                    .resolve_paragraph(&direct)
                    .suppress_line_numbers
                    .unwrap_or(false)
            })
    }

    #[wasm_bindgen(js_name = lineNumbering)]
    #[must_use]
    pub fn line_numbering(&self, node: &str) -> String {
        if self.document.definitions().sections.is_empty() {
            return "null".to_string();
        }
        let section = self.section_of(node);
        let rule = self
            .document
            .definitions()
            .sections
            .iter()
            .find(|candidate| candidate.id.node_id() == section)
            .map(|candidate| candidate.line_numbering)
            .unwrap_or_default();
        let payload = LineNumberingJson {
            section: section.to_string(),
            count_by: rule.count_by,
            start: rule.start,
            distance: rule.distance,
            restart: rule.restart,
            suppressed: self.paragraph_suppresses_line_numbers(node),
        };
        serde_json::to_string(&payload).unwrap_or_else(|_| "null".to_string())
    }

    #[wasm_bindgen(js_name = setLineNumbering)]
    pub fn set_line_numbering(&mut self, line_numbering_json: &str) -> Result<EditResult, JsValue> {
        let payload: LineNumberingJson = serde_json::from_str(line_numbering_json)
            .map_err(|e| to_js(format!("invalid line numbering payload: {e}")))?;
        let section = NodeId::from_str(&payload.section)
            .map(SectionId::new)
            .map_err(|_| to_js("invalid section id".to_string()))?;
        let caret = Pos::new(self.document.id(), 0);
        self.apply_action_caret(
            crate::docs::command::sections::set_line_numbering(
                section,
                LineNumbering {
                    count_by: payload.count_by,
                    start: payload.start,
                    distance: payload.distance,
                    restart: payload.restart,
                },
            ),
            caret,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = pageBorders)]
    #[must_use]
    pub fn page_borders(&self, node: &str) -> String {
        let sections = &self.document.definitions().sections;
        if sections.is_empty() {
            return "null".to_string();
        }
        let current = self.section_of(node);
        let borders = sections
            .iter()
            .find(|candidate| candidate.id.node_id() == current)
            .map(|candidate| candidate.page_borders.clone())
            .unwrap_or_default();
        serde_json::json!({
            "section": current.to_string(),
            "sections": sections
                .iter()
                .map(|candidate| candidate.id.node_id().to_string())
                .collect::<Vec<_>>(),
            "borders": borders,
        })
        .to_string()
    }

    #[wasm_bindgen(js_name = setPageBorders)]
    pub fn set_page_borders(&mut self, payload_json: &str) -> Result<EditResult, JsValue> {
        self.set_page_borders_inner(payload_json).map_err(to_js)
    }

    fn set_page_borders_inner(&mut self, payload_json: &str) -> Result<EditResult, String> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Payload {
            sections: Vec<String>,
            borders: PageBorders,
        }
        let payload: Payload = serde_json::from_str(payload_json)
            .map_err(|e| format!("invalid page borders payload: {e}"))?;
        let sections = payload
            .sections
            .iter()
            .map(|id| NodeId::from_str(id).map(SectionId::new))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "invalid section id".to_string())?;
        if sections.is_empty() {
            return Err("no section to apply page borders to".to_string());
        }
        let caret = Pos::new(self.document.id(), 0);
        self.apply_action_caret(
            crate::docs::command::sections::set_page_borders(&sections, &payload.borders),
            caret,
        )
    }

    #[wasm_bindgen(js_name = sectionLayout)]
    #[must_use]
    pub fn section_layout(&self, node: &str) -> String {
        let sections = &self.document.definitions().sections;
        if sections.is_empty() {
            return "null".to_string();
        }
        let current = self.section_of(node);
        let payload = SectionLayoutSectionsJson {
            current: current.to_string(),
            sections: sections
                .iter()
                .map(|section| SectionLayoutJson {
                    section: section.id.node_id().to_string(),
                    vertical_alignment: section.vertical_alignment,
                    page_number_format: section.page_numbering.format.clone(),
                    page_number_start: section.page_numbering.start,
                })
                .collect(),
        };
        serde_json::to_string(&payload).unwrap_or_else(|_| "null".to_string())
    }

    #[wasm_bindgen(js_name = setSectionLayout)]
    pub fn set_section_layout(&mut self, section_layout_json: &str) -> Result<EditResult, JsValue> {
        let payload: SectionLayoutJson = serde_json::from_str(section_layout_json)
            .map_err(|e| to_js(format!("invalid section layout payload: {e}")))?;
        let section = NodeId::from_str(&payload.section)
            .map(SectionId::new)
            .map_err(|_| to_js("invalid section id".to_string()))?;
        let caret = Pos::new(self.document.id(), 0);
        self.apply_action_caret(
            crate::docs::command::sections::set_section_layout(
                section,
                payload.page_number_format,
                payload.page_number_start,
                payload.vertical_alignment,
            ),
            caret,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = watermark)]
    #[must_use]
    pub fn watermark(&self, node: &str) -> String {
        if self.document.definitions().sections.is_empty() {
            return "null".to_string();
        }
        let section = self.section_of(node);
        let existing = self
            .document
            .definitions()
            .sections
            .iter()
            .find(|candidate| candidate.id.node_id() == section)
            .and_then(|candidate| candidate.watermark.as_ref());
        let payload = match existing {
            None => WatermarkJson {
                section: section.to_string(),
                kind: "none".to_string(),
                text: String::new(),
                font: None,
                size_half_points: None,
                color: "#c0c0c0".to_string(),
                bold: false,
                italic: false,
                layout: "diagonal".to_string(),
                semi_transparent: true,
                media: None,
                scale_percent: None,
                washout: true,
            },
            Some(watermark) => {
                let layout = match watermark.layout {
                    WatermarkLayout::Diagonal => "diagonal",
                    WatermarkLayout::Horizontal => "horizontal",
                }
                .to_string();
                match &watermark.content {
                    WatermarkContent::Text(text) => WatermarkJson {
                        section: section.to_string(),
                        kind: "text".to_string(),
                        text: text.text.clone(),
                        font: text.font.as_ref().map(|font| font.name.clone()),
                        size_half_points: text.size_half_points,
                        color: format!(
                            "#{:02x}{:02x}{:02x}",
                            text.color.r, text.color.g, text.color.b
                        ),
                        bold: text.bold,
                        italic: text.italic,
                        layout,
                        semi_transparent: watermark.semi_transparent,
                        media: None,
                        scale_percent: None,
                        washout: false,
                    },
                    WatermarkContent::Picture(picture) => WatermarkJson {
                        section: section.to_string(),
                        kind: "picture".to_string(),
                        text: String::new(),
                        font: None,
                        size_half_points: None,
                        color: String::new(),
                        bold: false,
                        italic: false,
                        layout,
                        semi_transparent: watermark.semi_transparent,
                        media: Some(picture.media.node_id().to_string()),
                        scale_percent: picture.scale_percent,
                        washout: picture.washout,
                    },
                }
            }
        };
        serde_json::to_string(&payload).unwrap_or_else(|_| "null".to_string())
    }

    #[wasm_bindgen(js_name = setWatermark)]
    pub fn set_watermark(&mut self, watermark_json: &str) -> Result<EditResult, JsValue> {
        let payload: WatermarkJson = serde_json::from_str(watermark_json)
            .map_err(|e| to_js(format!("invalid watermark payload: {e}")))?;
        let layout = if payload.layout == "horizontal" {
            WatermarkLayout::Horizontal
        } else {
            WatermarkLayout::Diagonal
        };
        let watermark = match payload.kind.as_str() {
            "none" => None,
            "text" => {
                let rgb = parse_hex_color(&payload.color)
                    .ok_or_else(|| to_js("invalid watermark colour".to_string()))?;
                Some(Box::new(crate::docs::command::sections::text_watermark(
                    payload.text.clone(),
                    payload.font.as_deref(),
                    payload.size_half_points,
                    crate::docs::command::objects::opaque(rgb),
                    payload.bold,
                    payload.italic,
                    layout,
                    payload.semi_transparent,
                )))
            }
            "picture" => {
                let media = payload
                    .media
                    .as_deref()
                    .and_then(|id| NodeId::from_str(id).ok())
                    .map(MediaId::new)
                    .ok_or_else(|| to_js("invalid watermark media id".to_string()))?;
                Some(Box::new(Watermark {
                    content: WatermarkContent::Picture(WatermarkPicture {
                        media,
                        scale_percent: payload.scale_percent,
                        washout: payload.washout,
                    }),
                    layout,
                    semi_transparent: payload.semi_transparent,
                }))
            }
            other => return Err(to_js(format!("unknown watermark kind {other:?}"))),
        };
        let ops = crate::docs::command::sections::set_watermark(&self.document, watermark);
        let caret = Pos::new(self.document.id(), 0);
        self.apply_action_caret(ops, caret).map_err(to_js)
    }

    fn drop_cap_pair(&self, node: &str) -> Option<(NodeId, NodeId)> {
        let Ok(id) = NodeId::from_str(node) else {
            return None;
        };
        let paragraphs: Vec<&Paragraph> = self
            .document
            .body()
            .iter()
            .filter_map(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(paragraph),
                _ => None,
            })
            .collect();
        let cascade = StyleCascade::new(self.document.definitions());
        paragraphs.windows(2).find_map(|pair| {
            let (cap, body) = (pair[0], pair[1]);
            if cap.id != id && body.id != id {
                return None;
            }
            let framed = cascade
                .resolve_paragraph(&cap.properties)
                .drop_cap_frame
                .is_some();
            let single = {
                let text = self.paragraph_text(cap.id);
                let mut chars = text.chars();
                chars.next().is_some() && chars.next().is_none()
            };
            (framed && single).then_some((cap.id, body.id))
        })
    }

    fn body_size_half_points(&self, body: NodeId) -> u32 {
        let cascade = StyleCascade::new(self.document.definitions());
        self.document
            .body()
            .iter()
            .find_map(|block| match block {
                BlockNode::Paragraph(paragraph) if paragraph.id == body => {
                    let style = paragraph.properties.style_ref;
                    let direct = paragraph.inlines.iter().find_map(|inline| match inline {
                        InlineNode::Run(run) => Some(run.properties.clone()),
                        _ => None,
                    })?;
                    Some(cascade.resolve_run(style, &direct))
                }
                _ => None,
            })
            .and_then(|resolved| resolved.size_half_points)
            .unwrap_or(22)
    }

    fn create_drop_cap(
        &mut self,
        node: &str,
        mode: DropCapMode,
        lines: u8,
    ) -> Result<EditResult, JsValue> {
        let id = NodeId::from_str(node).map_err(|_| to_js("invalid node id".to_string()))?;
        let properties = paragraph_properties(&self.document, id)
            .ok_or_else(|| to_js("no such paragraph".to_string()))?;
        let text = self
            .document
            .body()
            .iter()
            .find_map(|block| match block {
                BlockNode::Paragraph(paragraph) if paragraph.id == id => {
                    Some(self.paragraph_text(paragraph.id))
                }
                _ => None,
            })
            .ok_or_else(|| to_js("no such paragraph".to_string()))?;
        let cut = drop_cap_cut(&text).map_err(to_js)?;
        let new_id = self
            .edit_ids
            .next_id()
            .map_err(|_| to_js("node ids exhausted".to_string()))?;

        let mut leading = properties.clone();
        leading.drop_cap_frame = Some(drop_cap_frame(mode, lines));
        leading.keep_next = Some(true);
        leading.section_break = None;
        leading.page_break_before = Some(false);

        let caret = Pos::new(new_id, 0);
        self.apply_action_caret(
            vec![
                Operation::SplitParagraph {
                    at: Pos::new(id, cut),
                    new_id,
                    properties: Some(Box::new(SplitProperties {
                        leading,
                        trailing: properties,
                    })),
                },
                Operation::FormatText {
                    range: EditRange {
                        start: Pos::new(id, 0),
                        end: Pos::new(id, cut),
                    },
                    delta: FormatDelta {
                        size_half_points: Some(drop_cap_size_half_points(lines)),
                        ..FormatDelta::default()
                    },
                },
            ],
            caret,
        )
        .map_err(to_js)
    }

    fn reframe_drop_cap(
        &mut self,
        cap: NodeId,
        mode: DropCapMode,
        lines: u8,
    ) -> Result<EditResult, JsValue> {
        let mut properties = paragraph_properties(&self.document, cap)
            .ok_or_else(|| to_js("no such paragraph".to_string()))?;
        properties.drop_cap_frame = Some(drop_cap_frame(mode, lines));
        properties.keep_next = Some(true);
        let letter = self
            .document
            .body()
            .iter()
            .find_map(|block| match block {
                BlockNode::Paragraph(paragraph) if paragraph.id == cap => {
                    Some(self.paragraph_text(paragraph.id))
                }
                _ => None,
            })
            .unwrap_or_default();
        let end = u32::try_from(letter.len()).unwrap_or(1);
        self.apply_action_caret(
            vec![
                Operation::SetParagraphProperties {
                    node: cap,
                    properties: Box::new(properties),
                },
                Operation::FormatText {
                    range: EditRange {
                        start: Pos::new(cap, 0),
                        end: Pos::new(cap, end),
                    },
                    delta: FormatDelta {
                        size_half_points: Some(drop_cap_size_half_points(lines)),
                        ..FormatDelta::default()
                    },
                },
            ],
            Pos::new(cap, 0),
        )
        .map_err(to_js)
    }

    fn remove_drop_cap(&mut self, cap: NodeId, body: NodeId) -> Result<EditResult, JsValue> {
        let letter = self
            .document
            .body()
            .iter()
            .find_map(|block| match block {
                BlockNode::Paragraph(paragraph) if paragraph.id == cap => {
                    Some(self.paragraph_text(paragraph.id))
                }
                _ => None,
            })
            .unwrap_or_default();
        let end = u32::try_from(letter.len()).unwrap_or(1);
        let mut merged = paragraph_properties(&self.document, body).unwrap_or_default();
        merged.drop_cap_frame = None;
        self.apply_action_caret(
            vec![
                Operation::FormatText {
                    range: EditRange {
                        start: Pos::new(cap, 0),
                        end: Pos::new(cap, end),
                    },
                    delta: FormatDelta {
                        size_half_points: Some(self.body_size_half_points(body)),
                        ..FormatDelta::default()
                    },
                },
                Operation::JoinParagraphs {
                    first: cap,
                    second: body,
                    properties: Some(Box::new(merged)),
                },
            ],
            Pos::new(cap, 0),
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = dropCap)]
    #[must_use]
    pub fn drop_cap(&self, node: &str) -> String {
        let payload = self
            .drop_cap_pair(node)
            .and_then(|(cap, _body)| {
                paragraph_properties(&self.document, cap)?
                    .drop_cap_frame
                    .map(|frame| DropCapJson {
                        mode: match frame.mode {
                            DropCapMode::Drop => "drop",
                            DropCapMode::Margin => "margin",
                        }
                        .to_string(),
                        lines: u32::from(frame.lines),
                    })
            })
            .unwrap_or_else(|| DropCapJson {
                mode: "none".to_string(),
                lines: 3,
            });
        serde_json::to_string(&payload).unwrap_or_else(|_| "null".to_string())
    }

    #[wasm_bindgen(js_name = setDropCap)]
    pub fn set_drop_cap(
        &mut self,
        node: &str,
        mode: &str,
        lines: u32,
    ) -> Result<EditResult, JsValue> {
        let existing = self.drop_cap_pair(node);
        if mode == "none" {
            let Some((cap, body)) = existing else {
                return Ok(EditResult {
                    node: node.to_string(),
                    offset: 0,
                    revision: self.revision,
                    page_count: self.page_count(),
                    dirty: Vec::new(),
                    paste_loss: Vec::new(),
                    placed_object: String::new(),
                    anchor: None,
                });
            };
            return self.remove_drop_cap(cap, body);
        }
        let frame_mode = match mode {
            "drop" => DropCapMode::Drop,
            "margin" => DropCapMode::Margin,
            other => return Err(to_js(format!("unknown drop cap mode {other:?}"))),
        };
        let lines = u8::try_from(lines.clamp(1, 10)).unwrap_or(3);
        match existing {
            Some((cap, _)) => self.reframe_drop_cap(cap, frame_mode, lines),
            None => self.create_drop_cap(node, frame_mode, lines),
        }
    }

    #[wasm_bindgen(js_name = setSuppressLineNumbers)]
    pub fn set_suppress_line_numbers(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        on: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            toggle_paragraph_flag(&mut p.suppress_line_numbers, on);
        })
    }

    #[wasm_bindgen(js_name = paragraphIndent)]
    #[must_use]
    pub fn paragraph_indent(&self, node: &str) -> Indents {
        let ind = NodeId::from_str(node)
            .ok()
            .and_then(|nid| paragraph_properties(&self.document, nid))
            .and_then(|p| p.indentation);
        match ind {
            Some(i) => Indents {
                start_twip: i.start_twips.unwrap_or(0),
                end_twip: i.end_twips.unwrap_or(0),
                first_line_twip: i.first_line_twips.unwrap_or(0),
                hanging_twip: i.hanging_twips.unwrap_or(0),
            },
            None => Indents::default(),
        }
    }

    #[wasm_bindgen(js_name = paragraphSpacing)]
    #[must_use]
    pub fn paragraph_spacing(&self, node: &str) -> ParagraphSpacing {
        let Some(direct) = NodeId::from_str(node)
            .ok()
            .and_then(|nid| paragraph_properties(&self.document, nid))
        else {
            return ParagraphSpacing::default();
        };
        resolved_paragraph_spacing(&direct, &StyleCascade::new(self.document.definitions()))
    }

    #[wasm_bindgen(js_name = selectionParagraphState)]
    #[must_use]
    pub fn selection_paragraph_state(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> ParagraphState {
        let Ok((start, end)) = self.order_endpoints(start_node, start_offset, end_node, end_offset)
        else {
            return ParagraphState::default();
        };
        let properties: Vec<ParagraphProperties> = self
            .paragraphs_in_selection(start, end)
            .into_iter()
            .filter_map(|node| paragraph_properties(&self.document, node))
            .collect();
        if properties.is_empty() {
            return ParagraphState::default();
        }

        let alignment = uniform_slice(
            &properties
                .iter()
                .map(|p| p.alignment.unwrap_or(Alignment::Start))
                .collect::<Vec<_>>(),
        );
        let style = uniform_slice(
            &properties
                .iter()
                .map(|p| {
                    p.style_ref
                        .and_then(|id| self.document.definitions().styles.get(&id))
                        .and_then(|style| style.name.clone())
                        .unwrap_or_default()
                })
                .collect::<Vec<_>>(),
        );
        let indentation = |field: fn(Indentation) -> Option<i32>| {
            uniform_slice(
                &properties
                    .iter()
                    .map(|p| p.indentation.and_then(field).unwrap_or(0))
                    .collect::<Vec<_>>(),
            )
        };
        let spacing = |field: fn(Spacing) -> i32, default: i32| {
            uniform_slice(
                &properties
                    .iter()
                    .map(|p| p.spacing.map(field).unwrap_or(default))
                    .collect::<Vec<_>>(),
            )
        };
        let start_indent = indentation(|value| value.start_twips);
        let end_indent = indentation(|value| value.end_twips);
        let first_indent = indentation(|value| value.first_line_twips);
        let hanging_indent = indentation(|value| value.hanging_twips);
        let before = spacing(|value| value.before_twips.unwrap_or(-1), -1);
        let after = spacing(|value| value.after_twips.unwrap_or(-1), -1);
        let line_percent = spacing(
            |value| {
                if matches!(
                    value.line_rule,
                    None | Some(crate::docs::model::v1::LineRule::Auto)
                ) {
                    value.line_percent.map_or(0, i32::from)
                } else {
                    0
                }
            },
            0,
        );
        let keep_next = bool_selection_state(&properties, |p| p.keep_next.unwrap_or(false));
        let keep_lines = bool_selection_state(&properties, |p| p.keep_lines.unwrap_or(false));
        let page_break_before =
            bool_selection_state(&properties, |p| p.page_break_before.unwrap_or(false));
        let shading = uniform_slice(
            &properties
                .iter()
                .map(|p| p.shading.fill)
                .collect::<Vec<_>>(),
        );
        let borders = uniform_slice(
            &properties
                .iter()
                .map(|p| paragraph_border_mask(&p.borders))
                .collect::<Vec<_>>(),
        );

        ParagraphState {
            count: properties.len() as u32,
            alignment: alignment.map(alignment_name).unwrap_or_default().to_owned(),
            alignment_mixed: alignment.is_none(),
            style: style.clone().unwrap_or_default(),
            style_mixed: style.is_none(),
            start_twip: start_indent.unwrap_or_default(),
            start_mixed: start_indent.is_none(),
            end_twip: end_indent.unwrap_or_default(),
            end_mixed: end_indent.is_none(),
            first_line_twip: first_indent.unwrap_or_default(),
            first_line_mixed: first_indent.is_none(),
            hanging_twip: hanging_indent.unwrap_or_default(),
            hanging_mixed: hanging_indent.is_none(),
            before_twip: before.unwrap_or(-1),
            before_mixed: before.is_none(),
            after_twip: after.unwrap_or(-1),
            after_mixed: after.is_none(),
            line_percent: line_percent.unwrap_or_default().max(0) as u32,
            line_mixed: line_percent.is_none(),
            keep_next,
            keep_lines,
            page_break_before,
            shading: shading.flatten().map_or(-1, |color| pack_rgb(color) as i32),
            shading_mixed: shading.is_none(),
            border_edges: borders.unwrap_or_default(),
            borders_mixed: borders.is_none(),
        }
    }

    #[wasm_bindgen(js_name = documentStats)]
    #[must_use]
    pub fn document_stats(&self) -> DocStats {
        let mut ledger = self.stats.borrow_mut();
        if ledger.at != Some(self.revision) {
            ledger.rebuild(&self.document, self.revision);
        }
        DocStats {
            words: ledger.totals.words,
            characters: ledger.totals.characters,
            characters_with_spaces: ledger.totals.characters_with_spaces,
            paragraphs: ledger.paragraphs,
            pages: self.page_count(),
        }
    }

    #[wasm_bindgen(js_name = documentProperties)]
    #[must_use]
    pub fn document_properties(&self) -> String {
        let core = self
            .document
            .properties()
            .map(|p| p.core.clone())
            .unwrap_or_default();
        serde_json::to_string(&core).unwrap_or_else(|_| "{}".to_string())
    }

    #[wasm_bindgen(js_name = documentMetadata)]
    #[must_use]
    pub fn document_metadata(&self) -> String {
        let metadata = self.document.properties().cloned().unwrap_or_default();
        serde_json::to_string(&serde_json::json!({
            "core": metadata.core,
            "app": metadata.app,
            "custom": metadata.custom,
        }))
        .unwrap_or_else(|_| r#"{"core":{},"app":{},"custom":[]}"#.to_string())
    }

    #[wasm_bindgen(js_name = languageAt)]
    #[must_use]
    pub fn language_at(&self, node: &str, start: u32, end: u32) -> String {
        let Ok(nid) = NodeId::from_str(node) else {
            return String::new();
        };
        shared_language_in_range(&self.document, nid, start, end)
    }

    #[wasm_bindgen(js_name = listComments)]
    #[must_use]
    pub fn list_comments(&self) -> String {
        serde_json::to_string(&build_review_comment_summaries(&self.document))
            .unwrap_or_else(|_| "[]".to_string())
    }

    #[wasm_bindgen(js_name = listRevisions)]
    #[must_use]
    pub fn list_revisions(&self) -> String {
        serde_json::to_string(&build_review_revision_summaries(&self.document))
            .unwrap_or_else(|_| "[]".to_string())
    }

    #[wasm_bindgen(js_name = revisionThread)]
    pub fn revision_thread(&self, revision: &str) -> Result<String, JsValue> {
        self.revision_thread_inner(revision).map_err(to_js)
    }

    #[wasm_bindgen(js_name = setActiveAuthor)]
    pub fn set_active_author(
        &mut self,
        name: &str,
        initials: Option<String>,
        id: Option<String>,
    ) -> Result<(), JsValue> {
        let name = name.trim();
        if name.is_empty() {
            self.active_author = None;
            return Ok(());
        }
        validate_active_author_name(name).map_err(to_js)?;
        let initials = initials
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| derive_initials(name));
        let persist = self
            .active_author
            .take()
            .filter(|previous| previous.name == name)
            .and_then(|previous| previous.persist);
        self.active_author = Some(ActiveAuthor {
            name: name.to_owned(),
            initials,
            id,
            persist,
        });
        Ok(())
    }

    #[wasm_bindgen(js_name = activeAuthor)]
    #[must_use]
    pub fn active_author(&self) -> String {
        match &self.active_author {
            Some(author) => serde_json::json!({
                "name": author.name,
                "initials": author.initials,
                "id": author.id,
            })
            .to_string(),
            None => "null".to_string(),
        }
    }

    fn resolve_author(&self, author: Option<String>) -> Option<String> {
        author.or_else(|| self.active_author.as_ref().map(|a| a.name.clone()))
    }

    fn resolve_initials(&self, initials: Option<String>) -> Option<String> {
        initials.or_else(|| self.active_author.as_ref().map(|a| a.initials.clone()))
    }

    #[wasm_bindgen(js_name = addComment)]
    #[allow(clippy::too_many_arguments)]
    pub fn add_comment(
        &mut self,
        start_node: &str,
        start: u32,
        end_node: &str,
        end: u32,
        text: &str,
        author: Option<String>,
        initials: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, JsValue> {
        self.add_comment_inner(
            start_node, start, end_node, end, text, author, initials, date,
        )
        .map_err(to_js)
    }

    #[allow(clippy::too_many_arguments)]
    fn add_comment_inner(
        &mut self,
        start_node: &str,
        start: u32,
        end_node: &str,
        end: u32,
        text: &str,
        author: Option<String>,
        initials: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, String> {
        let author = self.resolve_author(author);
        let initials = self.resolve_initials(initials);
        let lowered = review_lower::add_comment(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            start_node,
            start,
            end_node,
            end,
            text,
            author,
            initials,
            date,
        )?;
        self.commit_review(lowered)
    }

    #[wasm_bindgen(js_name = setCommentResolved)]
    pub fn set_comment_resolved(
        &mut self,
        comment: &str,
        done: bool,
    ) -> Result<EditResult, JsValue> {
        let lowered =
            review_lower::set_comment_resolved(&self.document, comment, done).map_err(to_js)?;
        self.commit_review(lowered).map_err(to_js)
    }

    #[wasm_bindgen(js_name = replyToComment)]
    #[allow(clippy::too_many_arguments)]
    pub fn reply_to_comment(
        &mut self,
        parent: &str,
        text: &str,
        author: Option<String>,
        initials: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let author = self.resolve_author(author);
        let initials = self.resolve_initials(initials);
        let lowered = review_lower::reply_to_comment(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            parent,
            text,
            author,
            initials,
            date,
        )
        .map_err(to_js)?;
        self.commit_review(lowered).map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteComment)]
    pub fn delete_comment(&mut self, comment: &str) -> Result<EditResult, JsValue> {
        let lowered = review_lower::delete_comment(&self.document, comment).map_err(to_js)?;
        self.commit_review(lowered).map_err(to_js)
    }

    #[wasm_bindgen(js_name = updateComment)]
    pub fn update_comment(&mut self, comment: &str, text: &str) -> Result<EditResult, JsValue> {
        self.update_comment_inner(comment, text).map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteReply)]
    pub fn delete_reply(&mut self, reply: &str) -> Result<EditResult, JsValue> {
        self.delete_reply_inner(reply).map_err(to_js)
    }

    fn commit_review(&mut self, lowered: Lowered) -> Result<EditResult, String> {
        self.apply_action_caret_as(lowered.operations, lowered.caret, HistoryKind::Review)
    }

    fn review_typing_group(
        &self,
        node: &str,
        offset: u32,
        typing_session: Option<u32>,
    ) -> Option<RevisionGroup> {
        let start = Pos::new(NodeId::from_str(node).ok()?, offset);
        typing_session.and_then(|session| {
            self.typing_history
                .filter(|history| history.session == session && history.caret == start)
                .and_then(|history| history.review_group)
        })
    }

    fn commit_review_typing(
        &mut self,
        lowered: Lowered,
        start: Pos,
        typing_session: Option<u32>,
        insertion: bool,
    ) -> Result<EditResult, String> {
        match (typing_session, lowered.group) {
            (Some(session), Some(group)) => self.apply_review_typing_action(
                lowered.operations,
                lowered.caret,
                start,
                session,
                group,
                insertion,
                true,
            ),
            _ => self.commit_review(lowered),
        }
    }

    #[wasm_bindgen(js_name = suggestInsert)]
    #[allow(clippy::too_many_arguments)]
    pub fn suggest_insert(
        &mut self,
        node: &str,
        offset: u32,
        text: &str,
        author: Option<String>,
        date: Option<String>,
        typing_session: Option<u32>,
    ) -> Result<EditResult, JsValue> {
        let author = self.resolve_author(author);
        let continuing = self.review_typing_group(node, offset, typing_session);
        let lowered = review_lower::suggest_insert(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            node,
            offset,
            text,
            InsertStyle::Plain,
            author,
            date,
            continuing,
        )
        .map_err(to_js)?;
        let start = Pos::new(lowered.caret.node, offset);
        self.commit_review_typing(lowered, start, typing_session, true)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = suggestStyledInsert)]
    #[allow(clippy::too_many_arguments)]
    pub fn suggest_styled_insert(
        &mut self,
        node: &str,
        offset: u32,
        text: &str,
        bold: Option<bool>,
        italic: Option<bool>,
        underline: Option<bool>,
        strike: Option<bool>,
        size_half_points: Option<u32>,
        color: Option<String>,
        highlight: Option<String>,
        vert_align: Option<String>,
        font: Option<String>,
        author: Option<String>,
        date: Option<String>,
        typing_session: Option<u32>,
    ) -> Result<EditResult, JsValue> {
        let delta = review_format_delta(
            bold,
            italic,
            underline,
            strike,
            size_half_points,
            color,
            highlight,
            vert_align,
            font,
        );
        self.suggest_delta_insert(
            node,
            offset,
            text,
            delta,
            author,
            date,
            typing_session,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn suggest_delta_insert(
        &mut self,
        node: &str,
        offset: u32,
        text: &str,
        delta: FormatDelta,
        author: Option<String>,
        date: Option<String>,
        typing_session: Option<u32>,
        inherit_caret: bool,
    ) -> Result<EditResult, JsValue> {
        let author = self.resolve_author(author);
        let continuing = self.review_typing_group(node, offset, typing_session);
        let lowered = review_lower::suggest_insert(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            node,
            offset,
            text,
            InsertStyle::Delta {
                delta: &delta,
                inherit_caret,
            },
            author,
            date,
            continuing,
        )
        .map_err(to_js)?;
        let start = Pos::new(lowered.caret.node, offset);
        self.commit_review_typing(lowered, start, typing_session, true)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = suggestReplace)]
    #[allow(clippy::too_many_arguments)]
    pub fn suggest_replace(
        &mut self,
        node: &str,
        start: u32,
        end: u32,
        text: &str,
        author: Option<String>,
        date: Option<String>,
        typing_session: Option<u32>,
    ) -> Result<EditResult, JsValue> {
        let author = self.resolve_author(author);
        let lowered = review_lower::suggest_replace(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            node,
            start,
            end,
            text,
            author,
            date,
        )
        .map_err(to_js)?;
        let begin = Pos::new(lowered.caret.node, start);
        self.commit_review_typing(lowered, begin, typing_session, false)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = suggestDelete)]
    pub fn suggest_delete(
        &mut self,
        node: &str,
        start: u32,
        end: u32,
        author: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let author = self.resolve_author(author);
        let lowered = review_lower::suggest_delete(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            node,
            start,
            end,
            author,
            date,
        )
        .map_err(to_js)?;
        self.commit_review(lowered).map_err(to_js)
    }

    #[wasm_bindgen(js_name = setParagraphTracking)]
    pub fn set_paragraph_tracking(&mut self, enabled: bool, date: Option<String>) {
        self.paragraph_tracking = enabled.then_some(date);
    }

    fn track_paragraph_change(
        &mut self,
        current: &ParagraphProperties,
        next: ParagraphProperties,
    ) -> Result<ParagraphProperties, String> {
        let Some(date) = self.paragraph_tracking.clone() else {
            return Ok(next);
        };
        let author = self.resolve_author(None);
        review_lower::track_paragraph_change(&mut self.revision_ids, author, date, current, next)
    }

    #[wasm_bindgen(js_name = suggestSplit)]
    pub fn suggest_split(
        &mut self,
        node: &str,
        offset: u32,
        author: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let author = self.resolve_author(author);
        let lowered = review_lower::suggest_split(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            node,
            offset,
            author,
            date,
        )
        .map_err(to_js)?;
        self.commit_review(lowered).map_err(to_js)
    }

    #[wasm_bindgen(js_name = suggestDeleteParagraphMark)]
    pub fn suggest_delete_paragraph_mark(
        &mut self,
        node: &str,
        author: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, JsValue> {
        self.suggest_delete_paragraph_mark_inner(node, author, date)
            .map_err(to_js)
    }

    fn suggest_delete_paragraph_mark_inner(
        &mut self,
        node: &str,
        author: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, String> {
        let author = self.resolve_author(author);
        let lowered = review_lower::suggest_delete_paragraph_mark(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            node,
            author,
            date,
        )?;
        if lowered.operations.is_empty() {
            return Ok(self.finish_edit(lowered.caret));
        }
        self.commit_review(lowered)
    }

    #[wasm_bindgen(js_name = suggestDeleteRange)]
    pub fn suggest_delete_range(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        author: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, JsValue> {
        self.suggest_range_edit(
            start_node,
            start_offset,
            end_node,
            end_offset,
            None,
            author,
            date,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = suggestReplaceRange)]
    #[allow(clippy::too_many_arguments)]
    pub fn suggest_replace_range(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        text: &str,
        author: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, JsValue> {
        if text.is_empty() {
            return Err(to_js("suggested replacement requires text".to_string()));
        }
        self.suggest_range_edit(
            start_node,
            start_offset,
            end_node,
            end_offset,
            Some(text),
            author,
            date,
        )
        .map_err(to_js)
    }

    #[allow(clippy::too_many_arguments)]
    fn suggest_range_edit(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        text: Option<&str>,
        author: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, String> {
        let author = self.resolve_author(author);
        validate_authored_revision_author(author.as_deref())?;
        let (start, end) = self.order_endpoints(start_node, start_offset, end_node, end_offset)?;
        let nodes = self.paragraphs_in_selection(start, end);
        let lowered = review_lower::suggest_range_edit(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            start,
            end,
            &nodes,
            text,
            author,
            date,
        )?;
        self.commit_review(lowered)
    }

    #[wasm_bindgen(js_name = suggestFormat)]
    #[allow(clippy::too_many_arguments)]
    pub fn suggest_format(
        &mut self,
        node: &str,
        start: u32,
        end: u32,
        bold: Option<bool>,
        italic: Option<bool>,
        underline: Option<bool>,
        strike: Option<bool>,
        size_half_points: Option<u32>,
        color: Option<String>,
        highlight: Option<String>,
        vert_align: Option<String>,
        font: Option<String>,
        author: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, JsValue> {
        if start >= end
            || (bold.is_none()
                && italic.is_none()
                && underline.is_none()
                && strike.is_none()
                && size_half_points.is_none()
                && color.is_none()
                && highlight.is_none()
                && vert_align.is_none()
                && font.is_none())
        {
            return Err(to_js(
                "suggested formatting requires a range and change".to_string(),
            ));
        }
        let author = self.resolve_author(author);
        let lowered = review_lower::suggest_format(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            node,
            start,
            end,
            review_format_delta(
                bold,
                italic,
                underline,
                strike,
                size_half_points,
                color,
                highlight,
                vert_align,
                font,
            ),
            author,
            date,
        )
        .map_err(to_js)?;
        self.commit_review(lowered).map_err(to_js)
    }

    #[wasm_bindgen(js_name = decideRevision)]
    pub fn decide_revision(&mut self, revision: &str, accept: bool) -> Result<EditResult, JsValue> {
        let lowered =
            review_lower::decide_revision(&self.document, revision, accept).map_err(to_js)?;
        self.commit_review(lowered).map_err(to_js)
    }

    #[wasm_bindgen(js_name = decideMovePair)]
    pub fn decide_move_pair(
        &mut self,
        from_start: &str,
        to_start: &str,
        accept: bool,
    ) -> Result<EditResult, JsValue> {
        let lowered = review_lower::decide_move_pair(&self.document, from_start, to_start, accept)
            .map_err(to_js)?;
        self.commit_review(lowered).map_err(to_js)
    }

    #[wasm_bindgen(js_name = decideRevisionGroup)]
    pub fn decide_revision_group(
        &mut self,
        group: &str,
        accept: bool,
    ) -> Result<EditResult, JsValue> {
        let lowered =
            review_lower::decide_revision_group(&self.document, group, accept).map_err(to_js)?;
        self.commit_review(lowered).map_err(to_js)
    }

    #[wasm_bindgen(js_name = decideAllRevisions)]
    pub fn decide_all_revisions(&mut self, accept: bool) -> Result<EditResult, JsValue> {
        let lowered = review_lower::decide_all_revisions(&self.document, accept).map_err(to_js)?;
        self.commit_review(lowered).map_err(to_js)
    }

    #[wasm_bindgen(js_name = setDocumentProperties)]
    pub fn set_document_properties(
        &mut self,
        properties_json: &str,
    ) -> Result<EditResult, JsValue> {
        let core: crate::docs::model::v1::CoreProperties = serde_json::from_str(properties_json)
            .map_err(|e| to_js(format!("invalid document properties payload: {e}")))?;
        let caret = Pos::new(self.document.id(), 0);
        self.apply_action_caret(
            vec![Operation::SetCoreProperties {
                properties: Box::new(core),
            }],
            caret,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = setParagraphShading)]
    #[allow(clippy::too_many_arguments)]
    pub fn set_paragraph_shading(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        r: u8,
        g: u8,
        b: u8,
        clear: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            p.shading.fill = if clear {
                None
            } else {
                Some(RgbColor { r, g, b })
            };
        })
    }

    #[wasm_bindgen(js_name = setKeepWithNext)]
    pub fn set_keep_with_next(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        on: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            toggle_paragraph_flag(&mut p.keep_next, on);
        })
    }

    #[wasm_bindgen(js_name = setKeepLinesTogether)]
    pub fn set_keep_lines_together(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        on: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            toggle_paragraph_flag(&mut p.keep_lines, on);
        })
    }

    #[wasm_bindgen(js_name = setPageBreakBefore)]
    pub fn set_page_break_before(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        on: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            toggle_paragraph_flag(&mut p.page_break_before, on);
        })
    }

    #[wasm_bindgen(js_name = setParagraphDirection)]
    pub fn set_paragraph_direction(
        &mut self,
        sn: &str,
        so: u32,
        en: &str,
        eo: u32,
        rtl: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(sn, so, en, eo, |p| p.bidi = Some(rtl))
    }

    #[wasm_bindgen(js_name = setTextDirection)]
    pub fn set_text_direction(
        &mut self,
        sn: &str,
        so: u32,
        en: &str,
        eo: u32,
        rtl: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_run_format(
            sn,
            so,
            en,
            eo,
            FormatDelta {
                rtl: Some(rtl),
                ..Default::default()
            },
        )
    }

    #[wasm_bindgen(js_name = textDirectionState)]
    pub fn text_direction_state(&self, sn: &str, so: u32, en: &str, eo: u32) -> u8 {
        let Ok((start, end)) = self.order_endpoints(sn, so, en, eo) else {
            return 0;
        };
        if start == end {
            return u8::from(
                effective_caret_run_properties(&self.document, start.node, start.offset)
                    .is_some_and(|properties| properties.rtl.unwrap_or(false)),
            );
        }
        let index = ParagraphIndex::build(&self.document);
        let cascade = StyleCascade::new(self.document.definitions());
        let mut values = Vec::new();
        for (id, s, e) in self.selection_subranges(start, end) {
            let Some(p) = index.paragraph(id) else {
                continue;
            };
            let style = cascade.paragraph_style(&p.properties);
            values.extend(
                crate::docs::edit::run_properties_in_paragraph_range(p, s, e)
                    .into_iter()
                    .map(|r| cascade.resolve_run(style, r).rtl.unwrap_or(false)),
            );
        }
        uniform_slice(&values).map_or(2, u8::from)
    }

    #[wasm_bindgen(js_name = setParagraphWidowControl)]
    pub fn set_paragraph_widow_control(
        &mut self,
        sn: &str,
        so: u32,
        en: &str,
        eo: u32,
        on: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(sn, so, en, eo, |p| p.widow_control = Some(on))
    }

    #[wasm_bindgen(js_name = setParagraphContextualSpacing)]
    pub fn set_paragraph_contextual_spacing(
        &mut self,
        sn: &str,
        so: u32,
        en: &str,
        eo: u32,
        on: bool,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(sn, so, en, eo, |p| p.contextual_spacing = Some(on))
    }

    #[wasm_bindgen(js_name = setParagraphOutlineLevel)]
    pub fn set_paragraph_outline_level(
        &mut self,
        sn: &str,
        so: u32,
        en: &str,
        eo: u32,
        level: u8,
    ) -> Result<EditResult, JsValue> {
        if level > 9 {
            return Err(to_js("outline level must be 0..9".into()));
        }
        self.apply_paragraph_props(sn, so, en, eo, |p| p.outline_level = Some(level))
    }

    #[wasm_bindgen(js_name = selectionParagraphAdvanced)]
    pub fn selection_paragraph_advanced(&self, sn: &str, so: u32, en: &str, eo: u32) -> String {
        let Ok((start, end)) = self.order_endpoints(sn, so, en, eo) else {
            return "{}".into();
        };
        let cascade = StyleCascade::new(self.document.definitions());
        let properties: Vec<_> = self
            .selected_properties(start, end)
            .into_iter()
            .map(|(_, p)| cascade.resolve_paragraph(&p))
            .collect();
        let state = |f: fn(&ParagraphProperties) -> bool| {
            let values: Vec<_> = properties.iter().map(f).collect();
            match uniform_slice(&values) {
                Some(value) => u8::from(value),
                None => 2,
            }
        };
        let levels: Vec<_> = properties
            .iter()
            .map(|p| p.outline_level.unwrap_or(9))
            .collect();
        let outline = uniform_slice(&levels);
        let mixed = outline.is_none();
        serde_json::json!({"rtlState": state(|p| p.bidi.unwrap_or(false)), "widowState": state(|p| p.widow_control.unwrap_or(true)), "contextualState": state(|p| p.contextual_spacing.unwrap_or(false)), "outlineLevel": outline.unwrap_or(9), "outlineMixed": mixed}).to_string()
    }

    #[wasm_bindgen(js_name = paragraphAdvanced)]
    pub fn paragraph_advanced(&self, node: &str) -> String {
        let p = NodeId::from_str(node)
            .ok()
            .and_then(|id| paragraph_properties(&self.document, id))
            .unwrap_or_default();
        let p = StyleCascade::new(self.document.definitions()).resolve_paragraph(&p);
        serde_json::json!({"rtl": p.bidi.unwrap_or(false), "widowControl": p.widow_control.unwrap_or(true), "contextualSpacing": p.contextual_spacing.unwrap_or(false), "outlineLevel": p.outline_level.unwrap_or(9)}).to_string()
    }

    #[wasm_bindgen(js_name = setParagraphBorderAdvanced)]
    #[allow(clippy::too_many_arguments)]
    pub fn set_paragraph_border_advanced(
        &mut self,
        sn: &str,
        so: u32,
        en: &str,
        eo: u32,
        edges: &str,
        style: &str,
        r: u8,
        g: u8,
        b: u8,
        size: u32,
        padding: u32,
    ) -> Result<EditResult, JsValue> {
        if !matches!(
            edges,
            "none" | "box" | "top" | "bottom" | "left" | "right" | "between"
        ) || !(2..=96).contains(&size)
            || padding > 31
        {
            return Err(to_js("invalid paragraph border settings".into()));
        }
        let style = paragraph_border_style_token(style).map_err(to_js)?;
        let edge = BorderEdge {
            style: style.to_owned(),
            size_eighth_points: Some(size),
            color: Some(RgbColor { r, g, b }),
            space_points: Some(padding),
            theme_color: None,
        };
        self.apply_paragraph_props(sn, so, en, eo, |p| apply_advanced_border(p, edges, &edge))
    }

    #[wasm_bindgen(js_name = paragraphBorders)]
    pub fn paragraph_borders(&self, node: &str) -> String {
        let p = NodeId::from_str(node)
            .ok()
            .and_then(|id| paragraph_properties(&self.document, id))
            .unwrap_or_default();
        let p = StyleCascade::new(self.document.definitions()).resolve_paragraph(&p);
        serde_json::to_string(&p.borders).unwrap_or_else(|_| "{}".into())
    }

    #[wasm_bindgen(js_name = clearParagraphFormatting)]
    pub fn clear_paragraph_formatting(
        &mut self,
        sn: &str,
        so: u32,
        en: &str,
        eo: u32,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(sn, so, en, eo, reset_paragraph_presentation)
    }

    #[wasm_bindgen(js_name = setTabStopWithLeader)]
    #[allow(clippy::too_many_arguments)]
    pub fn set_tab_stop_with_leader(
        &mut self,
        sn: &str,
        so: u32,
        en: &str,
        eo: u32,
        position: i32,
        alignment: u8,
        leader: u8,
    ) -> Result<EditResult, JsValue> {
        if alignment > 4 || leader > 5 || !(0..=31680).contains(&position) {
            return Err(to_js("invalid tab alignment or leader".into()));
        }
        let leader = tab_leader_from_code(leader);
        self.apply_paragraph_props(sn, so, en, eo, |p| {
            p.tabs.retain(|t| t.position_twips != position);
            p.tabs.push(TabStop {
                position_twips: position,
                alignment: tab_alignment_from_code(alignment),
                leader,
            });
            p.tabs.sort_by_key(|t| t.position_twips);
        })
    }

    #[wasm_bindgen(js_name = paragraphTabsWithLeaders)]
    pub fn paragraph_tabs_with_leaders(&self, node: &str) -> Vec<i32> {
        NodeId::from_str(node)
            .ok()
            .and_then(|id| paragraph_properties(&self.document, id))
            .map(|p| {
                p.tabs
                    .iter()
                    .flat_map(|t| {
                        [
                            t.position_twips,
                            tab_alignment_code(t.alignment),
                            tab_leader_code(t.leader),
                        ]
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = setDefaultTabStop)]
    pub fn set_default_tab_stop(
        &mut self,
        node: &str,
        offset: u32,
        position_twips: i32,
    ) -> Result<EditResult, JsValue> {
        let caret = Pos::new(node_id(node)?, offset);
        self.apply_action_caret(vec![Operation::SetDefaultTabStop { position_twips }], caret)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = defaultTabStop)]
    pub fn default_tab_stop(&self) -> i32 {
        self.document
            .definitions()
            .settings
            .default_tab_stop
            .unwrap_or(720)
    }

    #[wasm_bindgen(js_name = setTabStop)]
    pub fn set_tab_stop(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        position_twips: i32,
        align_code: u8,
    ) -> Result<EditResult, JsValue> {
        let alignment = tab_alignment_from_code(align_code);
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            let leader = p
                .tabs
                .iter()
                .find(|t| t.position_twips == position_twips)
                .and_then(|t| t.leader);
            p.tabs.retain(|t| t.position_twips != position_twips);
            p.tabs.push(TabStop {
                position_twips,
                alignment,
                leader,
            });
            p.tabs.sort_by_key(|t| t.position_twips);
        })
    }

    #[wasm_bindgen(js_name = removeTabStop)]
    pub fn remove_tab_stop(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        position_twips: i32,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            p.tabs.retain(|t| t.position_twips != position_twips);
        })
    }

    #[wasm_bindgen(js_name = moveTabStop)]
    pub fn move_tab_stop(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        from_twips: i32,
        to_twips: i32,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            if let Some(t) = p.tabs.iter_mut().find(|t| t.position_twips == from_twips) {
                t.position_twips = to_twips;
            }
            p.tabs.retain(|t| t.position_twips >= 0);
            p.tabs.sort_by_key(|t| t.position_twips);
        })
    }

    #[wasm_bindgen(js_name = clearTabStops)]
    pub fn clear_tab_stops(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, |p| {
            p.tabs.clear();
        })
    }

    #[wasm_bindgen(js_name = paragraphTabs)]
    #[must_use]
    pub fn paragraph_tabs(&self, node: &str) -> Vec<i32> {
        NodeId::from_str(node)
            .ok()
            .and_then(|nid| paragraph_properties(&self.document, nid))
            .map(|p| {
                p.tabs
                    .iter()
                    .flat_map(|t| [t.position_twips, tab_alignment_code(t.alignment)])
                    .collect()
            })
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = selectionRunStyle)]
    #[must_use]
    pub fn selection_run_style(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> RunStyle {
        let Ok((start, end)) = self.order_endpoints(start_node, start_offset, end_node, end_offset)
        else {
            return RunStyle::default();
        };
        let mut properties = Vec::new();
        for (node, range_start, range_end) in self.selection_subranges(start, end) {
            properties.extend(effective_run_properties_in_range(
                &self.document,
                node,
                range_start,
                range_end,
            ));
        }
        run_style_from_effective_runs(&self.document, &properties)
    }

    #[wasm_bindgen(js_name = caretRunStyle)]
    #[must_use]
    pub fn caret_run_style(&self, node: &str, offset: u32) -> RunStyle {
        let Ok(nid) = NodeId::from_str(node) else {
            return RunStyle::default();
        };
        effective_caret_run_properties(&self.document, nid, offset)
            .map_or_else(RunStyle::default, |properties| {
                run_style_from_effective_runs(&self.document, &[properties])
            })
    }

    #[wasm_bindgen(js_name = lineSpacingAt)]
    #[must_use]
    pub fn line_spacing_at(&self, node: &str) -> u32 {
        self.paragraph_spacing(node).line_percent
    }

    #[wasm_bindgen(js_name = alignmentAt)]
    #[must_use]
    pub fn alignment_at(&self, node: &str, offset: u32) -> String {
        let _ = offset;
        let Ok(nid) = NodeId::from_str(node) else {
            return "start".into();
        };
        match paragraph_properties(&self.document, nid).and_then(|p| p.alignment) {
            Some(Alignment::Center) => "center",
            Some(Alignment::End) => "end",
            Some(Alignment::Justify) => "justify",
            _ => "start",
        }
        .into()
    }

    #[wasm_bindgen(js_name = setFont)]
    pub fn set_font(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        family: String,
    ) -> Result<EditResult, JsValue> {
        if family.is_empty() {
            return Err(to_js("empty font family".into()));
        }
        self.apply_run_format(
            start_node,
            start_offset,
            end_node,
            end_offset,
            FormatDelta {
                font: Some(family),
                ..FormatDelta::default()
            },
        )
    }

    #[wasm_bindgen(js_name = setParagraphStyle)]
    pub fn set_paragraph_style(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        style_name: &str,
    ) -> Result<EditResult, JsValue> {
        let style_ref = self.style_id_by_name(style_name);
        if !style_name.is_empty() && style_ref.is_none() {
            return Err(to_js(format!(
                refused!("style.unknown", "This document has no style named {0:?}."),
                style_name
            )));
        }
        self.apply_paragraph_props(start_node, start_offset, end_node, end_offset, move |p| {
            crate::docs::command::paragraph::ParagraphChange::Style(style_ref).apply(p);
        })
    }

    #[wasm_bindgen(js_name = listStyles)]
    #[must_use]
    pub fn list_styles(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .document
            .definitions()
            .styles
            .iter()
            .filter(|(_, style)| style.kind == StyleKind::Paragraph)
            .filter_map(|(_, style)| style.name.clone())
            .collect();
        names.sort();
        names.dedup();
        names
    }

    #[wasm_bindgen(js_name = paragraphStyleAt)]
    #[must_use]
    pub fn paragraph_style_at(&self, node: &str) -> String {
        let Ok(nid) = NodeId::from_str(node) else {
            return String::new();
        };
        paragraph_properties(&self.document, nid)
            .and_then(|p| p.style_ref)
            .and_then(|id| self.document.definitions().styles.get(&id).cloned())
            .and_then(|style| style.name)
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = stylePreview)]
    #[must_use]
    pub fn style_preview(&self, name: &str) -> StylePreview {
        let Some(id) = self.style_id_by_name(name) else {
            return StylePreview::default();
        };
        let cascade = StyleCascade::new(self.document.definitions());
        let anchor = ParagraphProperties {
            style_ref: Some(id),
            ..ParagraphProperties::default()
        };
        let run = cascade.resolve_run(cascade.paragraph_style(&anchor), &RunProperties::default());
        let paragraph = cascade.resolve_paragraph(&anchor);
        let scheme = self.document.definitions().font_scheme.as_ref();
        let font_family = requested_font_family(&run, scheme)
            .unwrap_or_else(|| crate::docs::layout::fonts::ROBOTO_FAMILY_NAME.to_owned());
        let color = match run.color {
            Some(Color::Rgb(c)) => format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b),
            _ => String::new(),
        };
        let alignment = match paragraph.alignment {
            Some(Alignment::Center) => "center",
            Some(Alignment::End) => "end",
            Some(Alignment::Justify) => "justify",
            _ => "start",
        }
        .to_owned();
        StylePreview {
            font_family,
            size_points: run.size_half_points.map_or(0.0, |hp| hp as f32 / 2.0),
            bold: run.bold.unwrap_or(false),
            italic: run.italic.unwrap_or(false),
            underline: run.underline.unwrap_or(false),
            color,
            alignment,
            spacing: spacing_view(paragraph.spacing),
        }
    }

    #[wasm_bindgen(js_name = updateStyleFromSelection)]
    pub fn update_style_from_selection(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        name: &str,
    ) -> Result<EditResult, JsValue> {
        let (start, _end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let id = self.style_id_by_name(name).ok_or_else(|| {
            to_js(format!(
                refused!("style.unknown", "This document has no style named {0:?}."),
                name
            ))
        })?;
        let mut style = self
            .document
            .definitions()
            .styles
            .get(&id)
            .cloned()
            .ok_or_else(|| to_js("style not found".into()))?;
        style.run = Some(self.selection_style_run(start));
        style.paragraph = Some(self.selection_style_paragraph(start, style.paragraph.clone()));
        self.apply_action_caret_as(
            vec![Operation::SetStyleDefinition {
                id,
                style: Some(Box::new(style)),
            }],
            start,
            HistoryKind::StyleChange,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = createStyleFromSelection)]
    pub fn create_style_from_selection(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        name: &str,
    ) -> Result<EditResult, JsValue> {
        let name = name.trim();
        if name.is_empty() {
            return Err(to_js(
                refused!("style.name-required", "Give the style a name.").into(),
            ));
        }
        if self.style_id_by_name(name).is_some() {
            return Err(to_js(format!(
                refused!("style.name-taken", "A style named {0:?} already exists."),
                name
            )));
        }
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let based_on = paragraph_properties(&self.document, start.node).and_then(|p| p.style_ref);
        let id = StyleId::new(
            self.edit_ids
                .next_id()
                .map_err(|_| to_js("id space exhausted".to_string()))?,
        );
        let style = Style {
            kind: StyleKind::Paragraph,
            is_default: false,
            name: Some(name.to_owned()),
            aliases: None,
            based_on,
            next: None,
            link: None,
            hidden: false,
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            q_format: true,
            locked: false,
            paragraph: Some(self.selection_style_paragraph(start, None)),
            run: Some(self.selection_style_run(start)),
            table: None,
            table_row: None,
            table_cell: None,
            conditional: Vec::new(),
            custom_style: false,
        };
        let mut ops = vec![Operation::SetStyleDefinition {
            id,
            style: Some(Box::new(style)),
        }];
        let by_id = ParagraphIndex::build(&self.document);
        for node in self.paragraphs_in_selection(start, end) {
            if let Some(mut props) = by_id.properties(node) {
                props.style_ref = Some(id);
                ops.push(Operation::SetParagraphProperties {
                    node,
                    properties: Box::new(props),
                });
            }
        }
        self.apply_action_caret_as(ops, start, HistoryKind::StyleChange)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = styleNext)]
    pub fn style_next(&self, name: &str) -> String {
        self.style_id_by_name(name)
            .and_then(|id| self.document.definitions().styles.get(&id))
            .and_then(|style| style.next)
            .and_then(|id| self.document.definitions().styles.get(&id))
            .and_then(|style| style.name.clone())
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = setStyleNext)]
    pub fn set_style_next(&mut self, name: &str, next_name: &str) -> Result<EditResult, JsValue> {
        let id = self
            .style_id_by_name(name)
            .ok_or_else(|| to_js("style.unknown: Choose an existing style.".into()))?;
        let next = if next_name.trim().is_empty() {
            None
        } else {
            Some(self.style_id_by_name(next_name).ok_or_else(|| {
                to_js("style.unknown-next: Choose an existing following style.".into())
            })?)
        };
        let mut style = self
            .document
            .definitions()
            .styles
            .get(&id)
            .cloned()
            .ok_or_else(|| to_js("style not found".into()))?;
        style.next = next;
        self.apply_action_caret_as(
            vec![Operation::SetStyleDefinition {
                id,
                style: Some(Box::new(style)),
            }],
            Pos::new(self.document.id(), 0),
            HistoryKind::StyleChange,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = restoreStyleDefault)]
    pub fn restore_style_default(&mut self, name: &str) -> Result<EditResult, JsValue> {
        let id = self
            .style_id_by_name(name)
            .ok_or_else(|| to_js("style.unknown: Choose an existing style.".into()))?;
        let style = self.saved_styles.get(&id).cloned().ok_or_else(|| {
            to_js(
                "style.no-saved-default: This style was created after the document was opened."
                    .into(),
            )
        })?;
        self.apply_action_caret_as(
            vec![Operation::SetStyleDefinition {
                id,
                style: Some(Box::new(style)),
            }],
            Pos::new(self.document.id(), 0),
            HistoryKind::StyleChange,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteStyle)]
    pub fn delete_style(&mut self, name: &str) -> Result<EditResult, JsValue> {
        self.delete_style_inner(name).map_err(to_js)
    }

    fn delete_style_inner(&mut self, name: &str) -> Result<EditResult, String> {
        let id = self
            .style_id_by_name(name)
            .ok_or_else(|| "style.unknown: Choose an existing style.".to_owned())?;
        if self
            .document
            .definitions()
            .styles
            .get(&id)
            .is_some_and(|s| s.is_default)
        {
            return Err(
                "style.default-delete: The document default style cannot be deleted.".into(),
            );
        }
        self.apply_action_caret_as(vec![Operation::SetStyleDefinition { id, style: None }],
            Pos::new(self.document.id(), 0), HistoryKind::StyleChange)
            .map_err(|error| if error == "ValueTooLarge" {
                "style.in-use: This style is used by document content or another definition. Apply another style before deleting it.".into()
            } else { error })
    }

    fn selection_style_run(&self, start: Pos) -> RunProperties {
        let mut run = effective_caret_run_properties(&self.document, start.node, start.offset)
            .unwrap_or_default();
        run.style_ref = None;
        run
    }

    fn selection_style_paragraph(
        &self,
        start: Pos,
        base: Option<ParagraphProperties>,
    ) -> ParagraphProperties {
        let cascade = StyleCascade::new(self.document.definitions());
        let effective = paragraph_properties(&self.document, start.node)
            .map(|direct| cascade.resolve_paragraph(&direct))
            .unwrap_or_default();
        let mut props = base.unwrap_or_default();
        props.alignment = effective.alignment;
        props.spacing = effective.spacing;
        props.indentation = effective.indentation;
        props
    }

    #[wasm_bindgen(js_name = setFold)]
    pub fn set_fold(&mut self, node: &str, collapsed: bool) -> Result<String, JsValue> {
        self.set_fold_inner(node, collapsed).map_err(to_js)
    }

    #[wasm_bindgen(js_name = foldAll)]
    pub fn fold_all(&mut self) -> Result<String, JsValue> {
        self.fold_to_level_inner(1).map_err(to_js)
    }

    #[wasm_bindgen(js_name = unfoldAll)]
    pub fn unfold_all(&mut self) -> Result<String, JsValue> {
        self.fold_to_level_inner(0).map_err(to_js)
    }

    #[wasm_bindgen(js_name = foldToLevel)]
    pub fn fold_to_level(&mut self, level: u8) -> Result<String, JsValue> {
        self.fold_to_level_inner(level).map_err(to_js)
    }

    #[wasm_bindgen(js_name = setFoldSet)]
    pub fn set_fold_set(&mut self, nodes_json: &str) -> Result<String, JsValue> {
        self.set_fold_set_inner(nodes_json).map_err(to_js)
    }

    #[wasm_bindgen(js_name = foldState)]
    #[must_use]
    pub fn fold_state(&self) -> String {
        let reason = self.fold_refusal().unwrap_or_default();
        let folded: Vec<String> = self.folds.iter().map(|id| id.to_string()).collect();
        serde_json::to_string(&serde_json::json!({
            "folded": folded,
            "available": reason.is_empty(),
            "withheldReason": reason,
        }))
        .unwrap_or_else(|_| {
            "{\"folded\":[],\"available\":false,\"withheldReason\":\"\"}".to_string()
        })
    }

    fn fold_refusal(&self) -> Option<String> {
        self.layout
            .is_windowed()
            .then(|| windowed_not_available("Folding a heading"))
    }

    fn set_fold_inner(&mut self, node: &str, collapsed: bool) -> Result<String, String> {
        if let Some(reason) = self.fold_refusal() {
            return Err(reason);
        }
        let id = NodeId::from_str(node).map_err(|_| format!("not a node id: {node}"))?;
        if collapsed && !self.is_heading(id) {
            return Err(format!(
                "only a heading can be folded, and {node} is not one"
            ));
        }
        let changed = if collapsed {
            self.folds.insert(id)
        } else {
            self.folds.remove(id)
        };
        if !changed {
            return Ok(self.fold_state());
        }
        self.relayout_for_fold();
        Ok(self.fold_state())
    }

    fn set_fold_set_inner(&mut self, nodes_json: &str) -> Result<String, String> {
        if let Some(reason) = self.fold_refusal() {
            return Err(reason);
        }
        let nodes: Vec<String> = serde_json::from_str(nodes_json)
            .map_err(|error| format!("fold set must be a JSON array of node ids: {error}"))?;
        let wanted: BTreeSet<NodeId> = nodes.iter().filter_map(|id| id.parse().ok()).collect();
        let cascade = StyleCascade::new(self.document.definitions());
        let mut folds = FoldSet::new();
        visit_paragraphs_all_surfaces(&self.document, &mut |paragraph| {
            if wanted.contains(&paragraph.id)
                && self
                    .heading_level_of(paragraph.properties.get(), &cascade)
                    .is_some()
            {
                folds.insert(paragraph.id);
            }
        });
        if folds == self.folds {
            return Ok(self.fold_state());
        }
        self.folds = folds;
        self.relayout_for_fold();
        Ok(self.fold_state())
    }

    fn fold_to_level_inner(&mut self, level: u8) -> Result<String, String> {
        if let Some(reason) = self.fold_refusal() {
            return Err(reason);
        }
        let level = level.min(10);
        let cascade = StyleCascade::new(self.document.definitions());
        let mut wanted = FoldSet::new();
        if level > 0 {
            visit_paragraphs_all_surfaces(&self.document, &mut |paragraph| {
                if let Some(found) = self.heading_level_of(paragraph.properties.get(), &cascade)
                    && found >= level
                {
                    wanted.insert(paragraph.id);
                }
            });
        }
        if wanted == self.folds {
            return Ok(self.fold_state());
        }
        self.folds = wanted;
        self.relayout_for_fold();
        Ok(self.fold_state())
    }

    fn is_heading(&self, node: NodeId) -> bool {
        let cascade = StyleCascade::new(self.document.definitions());
        let mut found = false;
        visit_paragraphs_all_surfaces(&self.document, &mut |paragraph| {
            if paragraph.id == node
                && self
                    .heading_level_of(paragraph.properties.get(), &cascade)
                    .is_some()
            {
                found = true;
            }
        });
        found
    }

    fn relayout_for_fold(&mut self) {
        self.galley_cache = GalleyCache::new();
        self.layout = BodyLayout::Whole(paginate_whole_cached(
            &self.document,
            &self.shaper,
            &mut self.galley_cache,
            ReviewView::Editing,
            self.layout_view,
            &self.folds,
        ));
        if self.markup_layout.is_some() {
            self.markup_layout = Some(paginate_whole_cached(
                &self.document,
                &self.shaper,
                &mut self.galley_cache,
                ReviewView::Markup,
                self.layout_view,
                &self.folds,
            ));
        }
        self.restore_reflow_table_scroll();
        self.revision += 1;
    }

    #[wasm_bindgen(js_name = documentOutline)]
    #[must_use]
    pub fn document_outline(&self) -> Vec<String> {
        let cascade = StyleCascade::new(self.document.definitions());
        let mut rows = Vec::new();
        visit_paragraphs_all_surfaces(&self.document, &mut |paragraph| {
            let Some(level) = self.heading_level_of(paragraph.properties.get(), &cascade) else {
                return;
            };
            let text = node_plain_text(&paragraph.inlines);
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                let collapsed = u8::from(self.folds.contains(paragraph.id));
                rows.push(format!(
                    "{level}\t{}\t{collapsed}\t{}",
                    paragraph.id,
                    trimmed.replace('\t', " ")
                ));
            }
        });
        rows
    }

    fn heading_level_of(&self, direct: &ParagraphProperties, cascade: &StyleCascade) -> Option<u8> {
        crate::docs::layout::fold::heading_level(direct, self.document.definitions(), cascade)
    }

    #[wasm_bindgen(js_name = accessibilityTreeWindow)]
    #[must_use]
    pub fn accessibility_tree_window(&self, start: u32, count: u32) -> String {
        let cascade = StyleCascade::new(self.document.definitions());
        let notes = NoteAnchorLengths::of(&self.document);
        let mut out = Vec::new();
        let mut owners = Vec::new();
        let mut seen = 0_usize;
        let start = start as usize;
        let limit = start.saturating_add(count as usize);
        self.collect_a11y_window(
            self.document.body(),
            &cascade,
            &notes,
            start,
            limit,
            &mut seen,
            &mut out,
            &mut owners,
        );
        serde_json::to_string(&serde_json::json!({
            "total": seen,
            "start": start.min(seen),
            "blocks": out,
            "nodes": owners,
        }))
        .unwrap_or_else(|_| "{\"total\":0,\"start\":0,\"blocks\":[]}".to_string())
    }

    #[wasm_bindgen(js_name = blockIndexOf)]
    #[must_use]
    pub fn block_index_of(&self, node: &str) -> i32 {
        let Ok(id) = NodeId::from_str(node) else {
            return -1;
        };
        fn contains(block: &BlockNode, id: NodeId) -> bool {
            match block {
                BlockNode::Paragraph(paragraph) => paragraph.id == id,
                BlockNode::Table(table) => table.rows.iter().any(|row| {
                    row.cells
                        .iter()
                        .any(|cell| cell.blocks.iter().any(|inner| contains(inner, id)))
                }),
                BlockNode::Sdt(sdt) => sdt.blocks.iter().any(|inner| contains(inner, id)),
                BlockNode::AltChunk(_) => false,
            }
        }
        self.document
            .body()
            .iter()
            .position(|block| contains(block, id))
            .and_then(|index| i32::try_from(index).ok())
            .unwrap_or(-1)
    }

    #[wasm_bindgen(js_name = blockNodeOf)]
    #[must_use]
    pub fn block_node_of(&self, node: &str) -> String {
        let Ok(id) = NodeId::from_str(node) else {
            return String::new();
        };
        self.document
            .body()
            .iter()
            .find(|block| block_holds(block, id))
            .map(|block| block_node_id(block).to_string())
            .unwrap_or_default()
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_a11y_window(
        &self,
        blocks: &[BlockNode],
        cascade: &StyleCascade,
        notes: &NoteAnchorLengths,
        start: usize,
        limit: usize,
        seen: &mut usize,
        out: &mut Vec<A11yBlockJson>,
        owners: &mut Vec<String>,
    ) {
        let mut suppress = None;
        for block in blocks {
            let index = *seen;
            *seen += 1;
            let visible = crate::docs::layout::fold::is_visible(
                &mut suppress,
                block,
                &self.folds,
                self.document.definitions(),
                cascade,
            );
            if !visible {
                continue;
            }
            if index >= start && index < limit {
                self.collect_a11y_blocks(std::slice::from_ref(block), cascade, notes, out);
                owners.resize(out.len(), block_node_id(block).to_string());
            }
        }
    }

    fn collect_a11y_blocks(
        &self,
        blocks: &[BlockNode],
        cascade: &StyleCascade,
        notes: &NoteAnchorLengths,
        out: &mut Vec<A11yBlockJson>,
    ) {
        self.collect_a11y_blocks_at(blocks, cascade, notes, 0, out);
    }

    fn collect_a11y_blocks_at(
        &self,
        blocks: &[BlockNode],
        cascade: &StyleCascade,
        notes: &NoteAnchorLengths,
        depth: u32,
        out: &mut Vec<A11yBlockJson>,
    ) {
        if depth > MAX_A11Y_NESTING {
            return;
        }
        for block in blocks {
            match block {
                BlockNode::Paragraph(paragraph) => {
                    let text = a11y_plain_text(&paragraph.inlines);
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        let text = trimmed.to_owned();
                        if let Some(level) =
                            self.heading_level_of(paragraph.properties.get(), cascade)
                        {
                            out.push(A11yBlockJson::Heading { level, text });
                        } else if let Some(reference) = paragraph.properties.numbering.as_ref() {
                            out.push(A11yBlockJson::ListItem {
                                ordered: self.numbering_ordered(reference),
                                level: reference.level,
                                text,
                            });
                        } else {
                            out.push(A11yBlockJson::Paragraph { text });
                        }
                    }
                    let label = (count_a11y_checkboxes(&paragraph.inlines) == 1).then_some(trimmed);
                    self.collect_a11y_inlines(
                        &paragraph.inlines,
                        cascade,
                        notes,
                        depth,
                        label,
                        out,
                    );
                }
                BlockNode::Table(table) => out.push(a11y_table_block(table, depth)),
                BlockNode::Sdt(sdt) => {
                    self.collect_a11y_blocks_at(&sdt.blocks, cascade, notes, depth, out);
                }
                BlockNode::AltChunk(_) => {}
            }
        }
    }

    fn collect_a11y_inlines(
        &self,
        inlines: &[InlineNode],
        cascade: &StyleCascade,
        notes: &NoteAnchorLengths,
        depth: u32,
        label: Option<&str>,
        out: &mut Vec<A11yBlockJson>,
    ) {
        for inline in inlines {
            match inline {
                InlineNode::Drawing(drawing) => out.push(A11yBlockJson::Image {
                    alt: drawing.descr.clone(),
                }),
                InlineNode::AnchoredDrawing(drawing) => out.push(A11yBlockJson::Image {
                    alt: drawing.descr.clone(),
                }),
                InlineNode::EmbeddedObject(_) => out.push(A11yBlockJson::Image { alt: None }),
                InlineNode::Math(math) => out.push(A11yBlockJson::Paragraph {
                    text: math_a11y_text(math),
                }),
                InlineNode::NoteReference(reference) => out.push(A11yBlockJson::Paragraph {
                    text: note_reference_a11y_text(notes, reference),
                }),
                InlineNode::TextBox(text_box) => {
                    self.collect_a11y_blocks_at(&text_box.blocks, cascade, notes, depth + 1, out);
                }
                InlineNode::Group(group) => {
                    self.collect_a11y_group(&group.children, cascade, notes, depth + 1, out);
                }
                InlineNode::Sdt(sdt) => {
                    if let Some(checkbox) = sdt_form_checkbox(sdt) {
                        let mut node = a11y_checkbox(sdt, checkbox);
                        if let Some(label) = label {
                            apply_visible_label(&mut node, label);
                        }
                        out.push(A11yBlockJson::Checkbox(node));
                    } else {
                        self.collect_a11y_inlines(&sdt.inlines, cascade, notes, depth, label, out);
                    }
                }
                InlineNode::Hyperlink(hyperlink) => {
                    self.collect_a11y_inlines(
                        &hyperlink.inlines,
                        cascade,
                        notes,
                        depth,
                        label,
                        out,
                    );
                }
                InlineNode::Field(field) => {
                    self.collect_a11y_inlines(&field.inlines, cascade, notes, depth, label, out);
                }
                InlineNode::Revision(revision)
                    if revision
                        .kind
                        .contributes_to(ReviewProjection::FinalWithMarkup) =>
                {
                    self.collect_a11y_inlines(&revision.inlines, cascade, notes, depth, label, out);
                }
                InlineNode::Revision(_) => {}
                InlineNode::HorizontalRule(_) => {}
                InlineNode::Run(_)
                | InlineNode::Tab(_)
                | InlineNode::PositionalTab(_)
                | InlineNode::Break(_)
                | InlineNode::Symbol(_)
                | InlineNode::NoteNumberMark(_)
                | InlineNode::NoBreakHyphen(_)
                | InlineNode::SoftHyphen(_)
                | InlineNode::CommentReference(_)
                | InlineNode::CommentRangeStart(_)
                | InlineNode::CommentRangeEnd(_)
                | InlineNode::BookmarkStart(_)
                | InlineNode::BookmarkEnd(_)
                | InlineNode::FieldRangeStart(_)
                | InlineNode::FieldRangeEnd(_)
                | InlineNode::MoveRangeStart(_)
                | InlineNode::MoveRangeEnd(_) => {}
            }
        }
    }

    fn collect_a11y_group(
        &self,
        children: &[GroupChild],
        cascade: &StyleCascade,
        notes: &NoteAnchorLengths,
        depth: u32,
        out: &mut Vec<A11yBlockJson>,
    ) {
        if depth > MAX_A11Y_NESTING {
            return;
        }
        for child in children {
            match child {
                GroupChild::Picture(picture) => out.push(A11yBlockJson::Image {
                    alt: picture.descr.clone(),
                }),
                GroupChild::TextBox(text_box) => {
                    self.collect_a11y_blocks_at(&text_box.blocks, cascade, notes, depth + 1, out);
                }
                GroupChild::Group(group) => {
                    self.collect_a11y_group(&group.children, cascade, notes, depth + 1, out);
                }
                GroupChild::Shape(_) => {}
            }
        }
    }

    fn numbering_ordered(&self, reference: &NumberingRef) -> bool {
        if Some(reference.instance) == self.numbered_list {
            return true;
        }
        if Some(reference.instance) == self.bullet_list {
            return false;
        }
        !matches!(
            self.list_format(reference.instance),
            Some(NumberFormat::Bullet)
        )
    }

    #[wasm_bindgen(js_name = undo)]
    pub fn undo(&mut self) -> Result<EditResult, JsValue> {
        self.undo_inner().map_err(to_js)
    }

    fn undo_inner(&mut self) -> Result<EditResult, String> {
        self.typing_history = None;
        let (group, operations) = loop {
            let group = self
                .log
                .undo_target()
                .ok_or_else(|| "nothing to undo".to_string())?;
            let operations = self.log.inverse_of(group);
            if operations.is_empty() {
                self.log.retire(group);
                continue;
            }
            break (group, operations);
        };
        let label = self.log.label_of(group).unwrap_or("Edit");
        let caret = self
            .apply_group(&operations, label, Coalesce::New, Origin::Undo { group })
            .map_err(|e| format!("undo failed: {e}"))?;
        let restored = self.replayed_selection(group, true);
        let mut result = self.finish_edit_with(caret, &damage_of(&operations));
        result.select(restored);
        Ok(result)
    }

    fn replayed_selection(
        &self,
        group: crate::docs::transaction::GroupId,
        undo: bool,
    ) -> Option<(Pos, Pos)> {
        let mut target = group;
        for _ in 0..self.log.commits().len().max(1) {
            let origin = self
                .log
                .commits()
                .find(|commit| commit.group() == target)?
                .origin();
            match origin {
                Origin::Edit => {
                    if self
                        .log
                        .label_of(target)
                        .is_some_and(HistoryKind::is_automatic_label)
                    {
                        return None;
                    }
                    let forward: Vec<&Operation> = self
                        .log
                        .commits()
                        .filter(|commit| commit.group() == target)
                        .flat_map(|commit| commit.operations().iter())
                        .collect();
                    let span = history_span(&forward, undo)?;
                    return [span.0, span.1]
                        .iter()
                        .all(|end| {
                            find_paragraph_any(&self.document, end.node).is_some_and(|paragraph| {
                                end.offset
                                    <= paragraph
                                        .inlines
                                        .iter()
                                        .map(crate::docs::edit::inline_text_len)
                                        .sum::<u32>()
                            })
                        })
                        .then_some(span);
                }
                Origin::Undo { group } | Origin::Redo { group } => target = group,
            }
        }
        None
    }

    #[wasm_bindgen(js_name = redo)]
    pub fn redo(&mut self) -> Result<EditResult, JsValue> {
        self.redo_inner().map_err(to_js)
    }

    fn redo_inner(&mut self) -> Result<EditResult, String> {
        self.typing_history = None;
        let group = self
            .log
            .redo_target()
            .ok_or_else(|| "nothing to redo".to_string())?;
        let label = self.log.label_of(group).unwrap_or("Edit");
        let operations = self.log.inverse_of(group);
        if operations.is_empty() {
            return Err("nothing to redo".to_string());
        }
        let caret = self
            .apply_group(&operations, label, Coalesce::New, Origin::Redo { group })
            .map_err(|e| format!("redo failed: {e}"))?;
        let restored = self.replayed_selection(group, false);
        let mut result = self.finish_edit_with(caret, &damage_of(&operations));
        result.select(restored);
        Ok(result)
    }

    #[wasm_bindgen(js_name = exportDocx)]
    pub fn export_docx(&self) -> Result<Vec<u8>, JsValue> {
        let document = self.with_persisted_author().map_err(to_js)?;
        write_document(&document, self.resources.as_map())
            .map_err(|e| to_js(format!("export failed: {e:?}")))
    }

    fn with_persisted_author(&self) -> Result<std::borrow::Cow<'_, Document>, String> {
        use std::borrow::Cow;
        Ok(match self.persisted_person()? {
            Some(person) => Cow::Owned(save_identity::with_person(&self.document, person)),
            None => Cow::Borrowed(&self.document),
        })
    }

    fn persisted_person(&self) -> Result<Option<crate::docs::model::v1::Person>, String> {
        let Some(author) = self.active_author.as_ref() else {
            return Ok(None);
        };
        let Some(presence) = author.persist.as_ref() else {
            return Ok(None);
        };
        let people = &self.document.definitions().people;
        if let Some(existing) = people.iter().find(|person| person.author == author.name) {
            return match &existing.presence {
                Some(held) if held != presence => Err(crate::docs::edit::refusal::marked(
                    "identity-name-collision",
                    "Two different people share this author name in the document, so Word could \
                     not tell their changes apart. Ask the application you opened this in to give \
                     them different names.",
                )),
                _ => Ok(None),
            };
        }
        let authored_comment = self
            .document
            .definitions()
            .comments
            .iter()
            .any(|(_, comment)| comment.author.as_deref() == Some(author.name.as_str()));
        let authored = authored_comment
            || build_review_revision_summaries(&self.document)
                .iter()
                .any(|revision| revision.author.as_deref() == Some(author.name.as_str()));
        Ok(authored.then(|| crate::docs::model::v1::Person {
            author: author.name.clone(),
            presence: Some(presence.clone()),
        }))
    }

    #[wasm_bindgen(getter, js_name = sourceFormat)]
    pub fn source_format(&self) -> String {
        self.format_state.source_format.clone()
    }

    #[wasm_bindgen(getter, js_name = importReportJson)]
    pub fn import_report_json(&self) -> String {
        self.format_state.import_report_json.clone()
    }

    #[wasm_bindgen(js_name = availableExportFormats)]
    pub fn available_export_formats(&self) -> Vec<String> {
        builtin_registry_with_limits(viewer_limits(), viewer_text_limits())
            .export_formats()
            .into_iter()
            .map(|format| format.as_str().to_owned())
            .collect()
    }

    #[wasm_bindgen(js_name = exportAs)]
    pub fn export_as(
        &mut self,
        format_id: &str,
        mode: &str,
    ) -> Result<WasmExportArtifact, JsValue> {
        self.export_as_inner(format_id, mode).map_err(to_js)
    }
}

#[derive(Debug)]
#[wasm_bindgen]
pub struct WasmExportArtifact {
    bytes: Vec<u8>,
    format: String,
    version: Option<String>,
    mime_type: String,
    suggested_extension: String,
    report_json: String,
}

#[wasm_bindgen]
impl WasmExportArtifact {
    #[wasm_bindgen(getter)]
    pub fn bytes(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn format(&self) -> String {
        self.format.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn version(&self) -> Option<String> {
        self.version.clone()
    }

    #[wasm_bindgen(getter, js_name = mimeType)]
    pub fn mime_type(&self) -> String {
        self.mime_type.clone()
    }

    #[wasm_bindgen(getter, js_name = suggestedExtension)]
    pub fn suggested_extension(&self) -> String {
        self.suggested_extension.clone()
    }

    #[wasm_bindgen(getter, js_name = reportJson)]
    pub fn report_json(&self) -> String {
        self.report_json.clone()
    }
}

struct BorrowedMedia<'a>(&'a BTreeMap<String, Vec<u8>>);

impl MediaSource for BorrowedMedia<'_> {
    fn media_bytes(&self, media: &str) -> Option<&[u8]> {
        self.0.get(media).map(Vec::as_slice)
    }
}

impl WasmDocument {
    fn revision_thread_inner(&self, revision: &str) -> Result<String, String> {
        let target = NodeId::from_str(revision)
            .map_err(|_| "invalid revision id".to_string())?
            .to_string();
        let revisions = build_review_revision_summaries(&self.document);
        let Some(revision) = revisions.iter().find(|entry| entry.id == target) else {
            return Err("revision not found".to_string());
        };
        let anchor = &revision.anchor;
        let comments = build_review_comment_summaries(&self.document)
            .into_iter()
            .filter(|comment| {
                comment.anchor.as_ref().is_some_and(|comment_anchor| {
                    comment_anchor.node == anchor.node
                        && review_ranges_overlap(
                            comment_anchor.start,
                            comment_anchor.end,
                            anchor.start,
                            anchor.end,
                        )
                })
            })
            .collect::<Vec<_>>();
        serde_json::to_string(&comments)
            .map_err(|_| "failed to serialize revision thread".to_string())
    }

    fn update_comment_inner(&mut self, comment: &str, text: &str) -> Result<EditResult, String> {
        let lowered = review_lower::update_comment(
            &self.document,
            &mut ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            comment,
            text,
        )?;
        self.commit_review(lowered)
    }

    fn delete_reply_inner(&mut self, reply: &str) -> Result<EditResult, String> {
        let lowered = review_lower::delete_reply(&self.document, reply)?;
        self.commit_review(lowered)
    }

    fn windowed_page_box(&self, index: usize) -> Option<Size> {
        if self.markup_layout.is_some() || !self.layout.is_windowed() {
            return None;
        }
        self.layout.page_box_at(index)
    }

    fn set_show_changes_inner(&mut self, on: bool) -> Result<(), String> {
        if on && self.layout.is_windowed() {
            return Err(windowed_not_available("The show-changes preview"));
        }
        self.markup_layout = on.then(|| {
            paginate_whole_cached(
                &self.document,
                &self.shaper,
                &mut self.galley_cache,
                ReviewView::Markup,
                self.layout_view,
                &self.folds,
            )
        });
        self.restore_reflow_table_scroll();
        Ok(())
    }

    fn set_formatting_marks_inner(&mut self, patch: &str) -> Result<String, String> {
        let patch: FormattingMarksPatch =
            serde_json::from_str(patch).map_err(|error| format!("formatting marks: {error}"))?;
        let mut marks = self.marks;
        if let Some(all) = patch.all {
            marks.paragraph = all;
            marks.tab = all;
            marks.space = all;
            marks.line_break = all;
            marks.page_break = all;
        }
        if let Some(on) = patch.paragraph {
            marks.paragraph = on;
        }
        if let Some(on) = patch.tab {
            marks.tab = on;
        }
        if let Some(on) = patch.space {
            marks.space = on;
        }
        if let Some(on) = patch.line_break {
            marks.line_break = on;
        }
        if let Some(on) = patch.page_break {
            marks.page_break = on;
        }
        if let Some(color) = patch.color {
            marks.color = match color {
                Some(text) => Some(parse_paint_color(&text)?),
                None => None,
            };
        }
        if marks != self.marks {
            self.marks = marks;
            self.revision += 1;
        }
        Ok(formatting_marks_json(self.marks))
    }

    fn set_layout_view_inner(
        &mut self,
        content_width_twip: i32,
        tile_height_twip: i32,
        gutter_twip: i32,
    ) -> Result<String, String> {
        let requested = if content_width_twip <= 0 {
            LayoutView::Paged
        } else {
            let tile = if tile_height_twip <= 0 {
                DEFAULT_TILE_HEIGHT
            } else {
                Twip(tile_height_twip)
            };
            LayoutView::reflow(Twip(content_width_twip), tile, Twip(gutter_twip))
                .map_err(|refused| refused.reason())?
        };
        if requested.is_reflow() && self.layout.is_windowed() {
            return Err(windowed_not_available("Reflow"));
        }
        if requested == self.layout_view {
            return Ok(self.layout_view());
        }
        self.layout_view = requested;
        if !requested.is_reflow() {
            self.reflow_table_scroll.clear();
        }
        self.galley_cache = GalleyCache::new();
        self.layout = BodyLayout::Whole(paginate_whole_cached(
            &self.document,
            &self.shaper,
            &mut self.galley_cache,
            ReviewView::Editing,
            self.layout_view,
            &self.folds,
        ));
        if self.markup_layout.is_some() {
            self.markup_layout = Some(paginate_whole_cached(
                &self.document,
                &self.shaper,
                &mut self.galley_cache,
                ReviewView::Markup,
                self.layout_view,
                &self.folds,
            ));
        }
        self.restore_reflow_table_scroll();
        self.revision += 1;
        Ok(self.layout_view())
    }

    fn set_reflow_table_scroll_inner(
        &mut self,
        index: usize,
        table: &str,
        offset_twip: i32,
    ) -> Option<Twip> {
        if !self.layout_view.is_reflow() {
            return None;
        }
        let table = NodeId::from_str(table).ok()?;
        let BodyLayout::Whole(layout) = &mut self.layout else {
            return None;
        };
        let applied = reflow_scroll::scroll_table(layout, index, table, Twip(offset_twip))?;
        if let Some(markup) = self.markup_layout.as_mut() {
            reflow_scroll::scroll_table(markup, index, table, applied);
        }
        self.reflow_table_scroll.insert(table, applied);
        Some(applied)
    }

    fn render_reflow_table_strip_inner(
        &mut self,
        index: u32,
        table: &str,
        dpi: f32,
    ) -> Result<PageBitmap, String> {
        if !self.layout_view.is_reflow() {
            return Err("a table strip exists only in reflow".to_owned());
        }
        let table = NodeId::from_str(table).map_err(|_| format!("not a node id: {table}"))?;
        let strip = reflow_scroll::table_strip_page(self.painted_layout(), index as usize, table)
            .ok_or_else(|| format!("tile {index} has no over-wide table {table}"))?;
        let width_px = strip.page_size.width.to_device_px(dpi).ceil() as u32;
        let height_px = strip.page_size.height.to_device_px(dpi).ceil() as u32;
        let mut surface = match self.document.background() {
            Some(c) => Surface::with_background(width_px, height_px, [c.r, c.g, c.b]),
            None => Surface::new(width_px, height_px),
        }
        .map_err(|e| format!("allocate surface: {e:?}"))?;
        let registry = self.shaper.registry();
        let fonts = RegistryFontSource::new(&registry);
        render(
            &compose_page_with(&strip, &ComposeOptions { marks: self.marks }),
            &mut surface,
            dpi,
            &fonts,
            &BorrowedMedia(self.resources.as_map()),
        );
        Ok(PageBitmap {
            width_px,
            height_px,
            rgba: surface.data().to_vec(),
        })
    }

    fn restore_reflow_table_scroll(&mut self) {
        self.write_reflow_table_scroll(false);
    }

    fn reset_reflow_table_scroll(&mut self) {
        self.write_reflow_table_scroll(true);
    }

    fn write_reflow_table_scroll(&mut self, reset: bool) {
        if self.reflow_table_scroll.is_empty() || !self.layout_view.is_reflow() {
            return;
        }
        if let BodyLayout::Whole(layout) = &mut self.layout {
            reflow_scroll::apply_table_scroll(layout, &self.reflow_table_scroll, reset);
        }
        if let Some(markup) = self.markup_layout.as_mut() {
            reflow_scroll::apply_table_scroll(markup, &self.reflow_table_scroll, reset);
        }
    }

    fn page_size_inner(&self, index: u32) -> Result<PageSize, String> {
        let total = self.page_count();
        if index >= total {
            return Err(format!("page index {index} out of range (0..{total})"));
        }
        let size = match self.windowed_page_box(index as usize) {
            Some(size) => size,
            None => {
                let page = self.render_page_of(index)?;
                self.page_box(page)
            }
        };
        Ok(PageSize {
            width_twip: size.width.raw(),
            height_twip: size.height.raw(),
        })
    }

    fn render_page_inner(&mut self, index: u32, dpi: f32) -> Result<PageBitmap, String> {
        self.ensure_page_resident(index);
        let page = self.render_page_of(index)?;
        let size = self.page_box(page);
        let width_px = size.width.to_device_px(dpi).ceil() as u32;
        let height_px = size.height.to_device_px(dpi).ceil() as u32;

        let mut surface = match self.document.background() {
            Some(c) => Surface::with_background(width_px, height_px, [c.r, c.g, c.b]),
            None => Surface::new(width_px, height_px),
        }
        .map_err(|e| format!("allocate surface: {e:?}"))?;

        let registry = self.shaper.registry();
        let fonts = RegistryFontSource::new(&registry);
        render(
            &compose_page_with(page, &ComposeOptions { marks: self.marks }),
            &mut surface,
            dpi,
            &fonts,
            &BorrowedMedia(self.resources.as_map()),
        );

        Ok(PageBitmap {
            width_px,
            height_px,
            rgba: surface.data().to_vec(),
        })
    }

    fn repaginate(&mut self) {
        self.galley_cache = GalleyCache::new();
        if self.layout.is_windowed() {
            self.layout.remeasure(&self.document, &self.shaper);
            return;
        }
        self.layout = BodyLayout::Whole(paginate_whole_cached(
            &self.document,
            &self.shaper,
            &mut self.galley_cache,
            ReviewView::Editing,
            self.layout_view,
            &self.folds,
        ));
        if self.markup_layout.is_some() {
            self.markup_layout = Some(paginate_whole_cached(
                &self.document,
                &self.shaper,
                &mut self.galley_cache,
                ReviewView::Markup,
                self.layout_view,
                &self.folds,
            ));
        }
        self.restore_reflow_table_scroll();
    }

    fn register_fonts_inner(&mut self, bytes: &[u8], lengths: &[u32]) -> Result<(), String> {
        if lengths.is_empty() {
            return Ok(());
        }
        if lengths.len() > MAX_HOST_FONT_FACES {
            return Err(format!(
                "font batch has {} faces; limit is {MAX_HOST_FONT_FACES}",
                lengths.len()
            ));
        }
        if bytes.len() > MAX_HOST_FONT_BYTES {
            return Err(format!(
                "font batch has {} bytes; limit is {MAX_HOST_FONT_BYTES}",
                bytes.len()
            ));
        }
        let mut total = 0usize;
        for &length in lengths {
            let length = usize::try_from(length).map_err(|_| "font length is too large")?;
            if length == 0 {
                return Err("font batch contains an empty face".into());
            }
            total = total
                .checked_add(length)
                .ok_or_else(|| "font batch length overflow".to_owned())?;
        }
        if total != bytes.len() {
            return Err(format!(
                "font batch lengths total {total} bytes, but payload has {}",
                bytes.len()
            ));
        }

        let mut start = 0usize;
        for &length in lengths {
            let end = start + length as usize;
            self.shaper.register_font(bytes[start..end].to_vec());
            start = end;
        }
        self.repaginate();
        Ok(())
    }

    fn unchecked_followup(&mut self, at: Pos) -> Option<(ParagraphProperties, Vec<Operation>)> {
        let checked = self.checklist_checked?;
        let (mut properties, level) = {
            let paragraph = find_paragraph_any(&self.document, at.node)?;
            let numbering = paragraph.properties.numbering.as_ref()?;
            if numbering.instance != checked {
                return None;
            }
            (paragraph.properties.get().clone(), numbering.level)
        };
        if at.offset != self.paragraph_text(at.node).len() as u32 {
            return None;
        }
        let (unchecked, install) = self.ensure_checklist(false).ok()?;
        properties.numbering = Some(NumberingRef {
            instance: unchecked,
            level,
        });
        Some((properties, install))
    }

    fn plain_text_ops(&mut self, start: Pos, text: &str) -> Result<(Vec<Operation>, Pos), String> {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut ops = Vec::new();
        let mut cursor = start;
        for (index, line) in normalized.split('\n').enumerate() {
            if index > 0 {
                let new_id = self
                    .edit_ids
                    .next_id()
                    .map_err(|_| "id space exhausted".to_owned())?;
                ops.push(Operation::SplitParagraph {
                    at: cursor,
                    new_id,
                    properties: None,
                });
                cursor = Pos::new(new_id, 0);
            }
            for (piece_index, piece) in line.split('\t').enumerate() {
                if piece_index > 0 {
                    let id = self
                        .edit_ids
                        .next_id()
                        .map_err(|_| "id space exhausted".to_owned())?;
                    let node = InlineNode::Tab(crate::docs::model::v1::Tab { id });
                    let width = crate::docs::edit::inline_text_len(&node);
                    ops.push(Operation::InsertInlineObject {
                        at: cursor,
                        node: Box::new(node),
                    });
                    cursor.offset = cursor
                        .offset
                        .checked_add(width)
                        .ok_or_else(|| "text offset overflow".to_owned())?;
                }
                if piece.is_empty() {
                    continue;
                }
                let byte_len = u32::try_from(piece.len())
                    .map_err(|_| "inserted text is too large".to_owned())?;
                ops.push(Operation::InsertText {
                    at: cursor,
                    text: piece.to_owned(),
                });
                cursor.offset = cursor
                    .offset
                    .checked_add(byte_len)
                    .ok_or_else(|| "text offset overflow".to_owned())?;
            }
        }
        Ok((ops, cursor))
    }

    #[allow(clippy::too_many_arguments)]
    fn styled_text_action(
        &mut self,
        node: NodeId,
        offset: u32,
        text: String,
        bold: Option<bool>,
        italic: Option<bool>,
        underline: Option<bool>,
        strike: Option<bool>,
        size_half_points: Option<u32>,
        color: Option<String>,
        highlight: Option<String>,
        vert_align: Option<String>,
        font: Option<String>,
        underline_style: Option<String>,
        underline_color: Option<String>,
        typing_session: Option<u32>,
    ) -> Result<EditResult, String> {
        if text.is_empty() {
            return Err("nothing to type".into());
        }
        let underline_style = underline_style
            .as_deref()
            .map(parse_underline_style)
            .transpose()?;
        let underline_color = match underline_color.as_deref() {
            None => None,
            Some("") | Some("auto") => Some(None),
            Some(color) => {
                Some(Some(parse_hex_color(color).ok_or_else(|| {
                    format!("invalid underline color: {color}")
                })?))
            }
        };
        let delta = FormatDelta {
            bold,
            italic,
            underline,
            underline_style,
            underline_color,
            strike,
            color: color.as_deref().and_then(parse_hex_color),
            highlight: highlight.as_deref().map(parse_highlight),
            size_half_points,
            vertical_alignment: vert_align.as_deref().map(|v| match v {
                "super" => VerticalAlignment::Superscript,
                "sub" => VerticalAlignment::Subscript,
                _ => VerticalAlignment::Baseline,
            }),
            font,
            rtl: None,
            character: None,
        };
        self.styled_delta_action(node, offset, text, delta, typing_session)
    }

    fn styled_delta_action(
        &mut self,
        node: NodeId,
        offset: u32,
        text: String,
        delta: FormatDelta,
        typing_session: Option<u32>,
    ) -> Result<EditResult, String> {
        if text.is_empty() {
            return Err("nothing to type".into());
        }
        let end = offset
            .checked_add(u32::try_from(text.len()).map_err(|_| "inserted text is too large")?)
            .ok_or("text offset overflow")?;
        let start = Pos::new(node, offset);
        let caret = Pos::new(node, end);
        let one_line = !text.contains('\r') && !text.contains('\n');
        let mut ops = vec![Operation::InsertText { at: start, text }];
        if delta != FormatDelta::default() {
            ops.push(Operation::FormatText {
                range: EditRange { start, end: caret },
                delta,
            });
        }
        match typing_session {
            Some(session) => self.apply_typing_action(ops, caret, start, session, true, one_line),
            None => self.apply_action_caret_as(ops, caret, HistoryKind::Typing),
        }
    }

    fn apply(&mut self, op: Operation) -> Result<EditResult, String> {
        let kind = history_kind_for_ops(core::slice::from_ref(&op));
        self.apply_action_as(vec![op], kind)
    }

    fn insert_note(
        &mut self,
        kind: NoteKind,
        node: &str,
        offset: u32,
    ) -> Result<EditResult, JsValue> {
        let node = node_id(node)?;
        let ids = &mut self.edit_ids;
        let lowered = crate::docs::command::notes::insert_note(
            kind,
            Pos::new(node, offset),
            None,
            &mut || ids.next_id().ok(),
        )
        .map_err(to_js)?;
        self.apply_action_caret_as(
            lowered.operations,
            Pos::new(lowered.body, 0),
            HistoryKind::NoteChange,
        )
        .map_err(to_js)
    }

    fn apply_action(&mut self, ops: Vec<Operation>) -> Result<EditResult, String> {
        let kind = history_kind_for_ops(&ops);
        self.apply_action_as(ops, kind)
    }

    fn replace_selection_as(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        text: String,
        kind: HistoryKind,
    ) -> Result<EditResult, String> {
        let (start, end) = self.order_endpoints(start_node, start_offset, end_node, end_offset)?;
        let (mut ops, start) = self.selection_delete_plan(start, end)?;
        if !text.is_empty() {
            ops.push(Operation::InsertText { at: start, text });
        }
        if ops.is_empty() {
            return Err("nothing to do".into());
        }
        self.apply_action_as(ops, kind)
    }

    fn apply_action_as(
        &mut self,
        ops: Vec<Operation>,
        kind: HistoryKind,
    ) -> Result<EditResult, String> {
        self.typing_history = None;
        if ops.is_empty() {
            return Err("empty edit".into());
        }
        let caret = self.apply_group(&ops, kind.label(), Coalesce::New, Origin::Edit)?;
        Ok(self.finish_edit_with(caret, &damage_of(&ops)))
    }

    fn apply_action_caret(
        &mut self,
        ops: Vec<Operation>,
        caret: Pos,
    ) -> Result<EditResult, String> {
        let kind = history_kind_for_ops(&ops);
        self.apply_action_caret_as(ops, caret, kind)
    }

    fn apply_action_caret_as(
        &mut self,
        ops: Vec<Operation>,
        caret: Pos,
        kind: HistoryKind,
    ) -> Result<EditResult, String> {
        self.typing_history = None;
        if ops.is_empty() {
            return Err("empty edit".into());
        }
        self.apply_group(&ops, kind.label(), Coalesce::New, Origin::Edit)?;
        Ok(self.finish_edit_with(caret, &damage_of(&ops)))
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_typing_action(
        &mut self,
        ops: Vec<Operation>,
        caret: Pos,
        start: Pos,
        session: u32,
        may_merge: bool,
        keep_open: bool,
    ) -> Result<EditResult, String> {
        if ops.is_empty() {
            return Err("empty typing edit".into());
        }
        let coalesce = if self.merges_with_open_gesture(may_merge, session, start) {
            Coalesce::Continue
        } else {
            Coalesce::New
        };
        match self.apply_group(&ops, HistoryKind::Typing.label(), coalesce, Origin::Edit) {
            Ok(_) => {
                self.typing_history = keep_open.then_some(TypingHistory {
                    session,
                    caret,
                    review_group: None,
                });
                Ok(self.finish_edit_with(caret, &damage_of(&ops)))
            }
            Err(error) => {
                self.typing_history = None;
                Err(error)
            }
        }
    }

    fn merges_with_open_gesture(&self, may_merge: bool, session: u32, start: Pos) -> bool {
        may_merge
            && self.log.redo_target().is_none()
            && self.log.undo_target().is_some()
            && self
                .typing_history
                .is_some_and(|previous| previous.session == session && previous.caret == start)
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_review_typing_action(
        &mut self,
        ops: Vec<Operation>,
        caret: Pos,
        start: Pos,
        session: u32,
        group: RevisionGroup,
        may_merge: bool,
        keep_open: bool,
    ) -> Result<EditResult, String> {
        if ops.is_empty() {
            return Err("empty review typing edit".into());
        }
        let merge = self.merges_with_open_gesture(may_merge, session, start)
            && self
                .typing_history
                .is_some_and(|previous| previous.review_group == Some(group));
        let coalesce = if merge {
            Coalesce::ContinueKeepingFirstInverse
        } else {
            Coalesce::New
        };
        match self.apply_group(
            &ops,
            HistoryKind::ReviewTyping.label(),
            coalesce,
            Origin::Edit,
        ) {
            Ok(_) => {
                self.typing_history = keep_open.then_some(TypingHistory {
                    session,
                    caret,
                    review_group: Some(group),
                });
                Ok(self.finish_edit_with(caret, &damage_of(&ops)))
            }
            Err(error) => {
                self.typing_history = None;
                Err(error)
            }
        }
    }

    fn refuse_if_protected(&self, ops: &[Operation]) -> Result<(), String> {
        crate::docs::edit::access::refuse_if_not_permitted(
            Some(&self.document),
            ops,
            self.capabilities,
        )
        .map_err(|refusal| refusal.reason().to_owned())?;
        content_controls::refuse_if_locked(&self.document, ops)?;
        if self.editing_a_form_field {
            return Ok(());
        }
        crate::docs::edit::protection::refuse_if_protected(&self.document, ops, self.capabilities)
            .map_err(|refusal| refusal.reason().to_owned())?;
        if !crate::docs::edit::protection::forms(&self.document) {
            return Ok(());
        }
        for op in ops {
            if crate::docs::edit::protection::exempt_from_protection(op, self.capabilities) {
                continue;
            }
            if self.forms_leave_open(op) {
                continue;
            }
            if !self.op_is_inside_a_form_field(op)
                && !content_controls::fills_a_control(&self.document, &self.form_roles, op)
            {
                return Err(refused!(
                    "document.protected-forms-only",
                    "This document is protected: only its form fields can be edited."
                )
                .to_owned());
            }
        }
        Ok(())
    }

    fn forms_leave_open(&self, op: &Operation) -> bool {
        let definitions = self.document.definitions();
        let open = |section: SectionId| definitions.section_form_protection(section) == Some(false);
        if !definitions
            .sections
            .iter()
            .any(|boundary| open(boundary.id))
        {
            return false;
        }
        operation_paragraphs(op).is_some_and(|paragraphs| {
            paragraphs
                .iter()
                .all(|paragraph| body_section_of(&self.document, *paragraph).is_some_and(open))
        })
    }

    fn op_is_inside_a_form_field(&self, op: &Operation) -> bool {
        let Some((node, offset)) = operation_write_position(op) else {
            return false;
        };
        let Some(paragraph) = find_paragraph_any(&self.document, node) else {
            return false;
        };
        text_form_field_at_offset(&paragraph.inlines, offset, &mut 0)
    }

    fn apply_group(
        &mut self,
        ops: &[Operation],
        label: &'static str,
        coalesce: Coalesce,
        origin: Origin,
    ) -> Result<Pos, String> {
        self.refuse_if_protected(ops)?;
        if self.layout.is_windowed() {
            return Err(windowed_not_available("Editing"));
        }
        self.next_transaction = self.next_transaction.saturating_add(1);
        let ops = self.cascade_chart_projections(ops);
        let transaction = Transaction::reserve(
            TransactionId::new(self.next_transaction),
            self.log.head(),
            label,
            &mut self.edit_ids,
            ops,
        )
        .ok_or_else(|| "id space exhausted".to_owned())?
        .coalescing(coalesce)
        .with_origin(origin);
        let commit =
            self.log
                .apply(&mut self.document, transaction)
                .map_err(|error| match error {
                    crate::docs::transaction::TransactionError::Edit(error) => error
                        .reason()
                        .map_or_else(|| format!("{error:?}"), str::to_owned),
                    envelope => envelope.to_string(),
                })?;
        let caret = match (
            commit.operations().last(),
            commit.inverse_operations().first(),
        ) {
            (Some(last), inverse) => caret_after(last, inverse, &self.document),
            (None, _) => Pos::new(self.document.id(), 0),
        };
        Ok(caret)
    }

    fn cascade_chart_projections(&self, ops: &[Operation]) -> Vec<Operation> {
        let charts = &self.document.definitions().charts;
        if charts.is_empty() {
            return ops.to_vec();
        }
        let mut removed: Vec<NodeId> = Vec::new();
        let reinserted: Vec<NodeId> = ops
            .iter()
            .filter_map(|op| match op {
                Operation::InsertInlineObject { node, .. } => Some(node.id()),
                _ => None,
            })
            .collect();
        for op in ops {
            if let Operation::DeleteObject { object } | Operation::RemoveInlineObject { object } =
                op
            {
                if reinserted.contains(object) {
                    continue;
                }
                if charts.iter().any(|(_, chart)| chart.object == *object) {
                    removed.push(*object);
                    continue;
                }
                for blocks in surface_block_lists(&self.document) {
                    if chart_objects_under_in_blocks(blocks, *object, &mut removed) {
                        break;
                    }
                }
            }
        }
        if removed.is_empty() {
            return ops.to_vec();
        }
        let mut out: Vec<Operation> = self
            .document
            .definitions()
            .charts
            .iter()
            .filter(|(_, chart)| removed.contains(&chart.object))
            .map(|(id, _)| Operation::SetChartDefinition {
                id: *id,
                chart: None,
            })
            .collect();
        if out.is_empty() {
            return ops.to_vec();
        }
        out.extend(ops.iter().cloned());
        out
    }

    fn finish_edit(&mut self, caret: Pos) -> EditResult {
        self.finish_edit_with(caret, &DirtySet::new())
    }

    fn finish_edit_with(&mut self, caret: Pos, damage: &DirtySet) -> EditResult {
        let before = self.revision;
        self.revision += 1;
        self.stats
            .get_mut()
            .advance(&self.document, damage, before, self.revision);
        self.reset_reflow_table_scroll();
        let previous = match std::mem::replace(
            &mut self.layout,
            BodyLayout::Whole(PaginatedLayout::default()),
        ) {
            BodyLayout::Whole(layout) => Some(layout),
            windowed => {
                self.layout = windowed;
                None
            }
        };
        let update = paginate_document_after_edit_folded(
            &self.document,
            &self.shaper,
            &mut self.galley_cache,
            damage,
            ReviewView::Editing,
            previous,
            self.layout_view,
            &self.folds,
        );
        let dirty = match self.markup_layout.take() {
            Some(previous) => {
                let markup = paginate_document_after_edit_folded(
                    &self.document,
                    &self.shaper,
                    &mut self.galley_cache,
                    damage,
                    ReviewView::Markup,
                    Some(previous),
                    self.layout_view,
                    &self.folds,
                );
                let dirty = pages_to_repaint(&markup);
                self.markup_layout = Some(markup.layout);
                dirty
            }
            None => pages_to_repaint(&update),
        };
        self.layout = BodyLayout::Whole(update.layout);
        self.restore_reflow_table_scroll();
        let dirty = if damage.is_all() {
            (0..self.page_count()).collect()
        } else {
            dirty
        };
        EditResult {
            node: caret.node.to_string(),
            offset: caret.offset,
            revision: self.revision,
            page_count: self.page_count(),
            dirty,
            paste_loss: Vec::new(),
            placed_object: String::new(),
            anchor: None,
        }
    }

    fn paragraph_text(&self, node: NodeId) -> String {
        let mut nodes: Vec<(NodeId, String)> = Vec::new();
        collect_block_text_all_surfaces(&self.document, &mut nodes);
        nodes
            .into_iter()
            .find(|(id, _)| *id == node)
            .map(|(_, text)| text)
            .unwrap_or_default()
    }

    fn ordered_paragraphs(&self) -> Vec<(NodeId, u32)> {
        self.ordered_paragraphs_by_surface()
            .into_iter()
            .map(|(id, len, _)| (id, len))
            .collect()
    }

    fn ordered_paragraphs_by_surface(&self) -> Vec<(NodeId, u32, usize)> {
        let mut out = Vec::new();
        let mut text = String::new();
        for (surface, blocks) in surface_block_lists(&self.document).into_iter().enumerate() {
            visit_paragraphs(blocks, &mut |paragraph| {
                text.clear();
                append_node_plain_text(
                    &paragraph.inlines,
                    ReviewProjection::FinalWithMarkup,
                    &mut text,
                );
                out.push((paragraph.id, text.len() as u32, surface));
            });
        }
        out
    }

    fn paragraph_container_map(&self) -> BTreeMap<NodeId, usize> {
        fn walk(
            blocks: &[BlockNode],
            container: usize,
            next_id: &mut usize,
            out: &mut BTreeMap<NodeId, usize>,
        ) {
            for block in blocks {
                match block {
                    BlockNode::Paragraph(p) => {
                        out.insert(p.id, container);
                    }
                    BlockNode::Table(t) => {
                        for row in &t.rows {
                            for cell in &row.cells {
                                let cell_container = *next_id;
                                *next_id += 1;
                                walk(&cell.blocks, cell_container, next_id, out);
                            }
                        }
                    }
                    BlockNode::Sdt(sdt) => {
                        let sdt_container = *next_id;
                        *next_id += 1;
                        walk(&sdt.blocks, sdt_container, next_id, out);
                    }
                    BlockNode::AltChunk(_) => {}
                }
            }
        }
        let mut out = BTreeMap::new();
        let mut next_id = 1usize;
        walk(self.document.body(), 0, &mut next_id, &mut out);
        out
    }

    fn order_endpoints(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Result<(Pos, Pos), String> {
        let s_node = NodeId::from_str(start_node).map_err(|_| "invalid start node".to_string())?;
        let e_node = NodeId::from_str(end_node).map_err(|_| "invalid end node".to_string())?;
        let paras = self.ordered_paragraphs();
        let si = paras
            .iter()
            .position(|(id, _)| *id == s_node)
            .ok_or("start node not found")?;
        let ei = paras
            .iter()
            .position(|(id, _)| *id == e_node)
            .ok_or("end node not found")?;
        let a = Pos::new(s_node, start_offset);
        let b = Pos::new(e_node, end_offset);
        if (si, start_offset) <= (ei, end_offset) {
            Ok((a, b))
        } else {
            Ok((b, a))
        }
    }

    fn selection_delete_ops(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Result<Vec<Operation>, String> {
        let (start, end) = self.order_endpoints(start_node, start_offset, end_node, end_offset)?;
        self.selection_delete_ops_ordered(start, end)
    }

    fn selection_delete_ops_ordered(&self, start: Pos, end: Pos) -> Result<Vec<Operation>, String> {
        self.selection_delete_plan(start, end).map(|(ops, _)| ops)
    }

    fn selection_delete_plan(&self, start: Pos, end: Pos) -> Result<(Vec<Operation>, Pos), String> {
        if start.node == end.node {
            if start.offset == end.offset {
                return Ok((Vec::new(), start));
            }
            return Ok((
                vec![Operation::DeleteText {
                    range: EditRange { start, end },
                }],
                start,
            ));
        }
        let stories = self.ordered_paragraphs_by_surface();
        let index: HashMap<NodeId, usize> = stories
            .iter()
            .enumerate()
            .map(|(at, (id, _, _))| (*id, at))
            .collect();
        let mut si = *index.get(&start.node).ok_or("start not found")?;
        let mut ei = *index.get(&end.node).ok_or("end not found")?;
        if stories[si].2 != stories[ei].2 {
            return Err("selection crosses editing surfaces".to_owned());
        }
        let paras: Vec<(NodeId, u32)> = stories.iter().map(|(id, len, _)| (*id, *len)).collect();
        let mut start = start;
        let mut end = end;

        let mut tables: Vec<(NodeId, usize, usize, Vec<NodeId>)> = Vec::new();
        for block in self.document.body() {
            let BlockNode::Table(table) = block else {
                continue;
            };
            let mut inside = Vec::new();
            crate::docs::model::v1::visit_paragraphs(std::slice::from_ref(block), &mut |p| {
                inside.push(p.id);
            });
            let mut positions = inside.iter().filter_map(|id| index.get(id).copied());
            let Some(first) = positions.next() else {
                continue;
            };
            let last = positions.fold(first, usize::max);
            tables.push((table.id, first, last, inside));
        }

        let mut removed: Vec<NodeId> = Vec::new();
        let mut gone: std::collections::HashSet<NodeId> = std::collections::HashSet::new();
        let mut remove = |table: &(NodeId, usize, usize, Vec<NodeId>),
                          removed: &mut Vec<NodeId>| {
            removed.push(table.0);
            gone.extend(table.3.iter().copied());
        };
        for table in &tables {
            if table.1 == si && start.offset == 0 && table.2 < ei {
                remove(table, &mut removed);
                si = table.2 + 1;
                start = Pos::new(paras[si].0, 0);
            }
        }
        for table in tables.iter().rev() {
            if table.2 == ei && end.offset == paras[ei].1 && table.1 > si {
                remove(table, &mut removed);
                ei = table.1 - 1;
                end = Pos::new(paras[ei].0, paras[ei].1);
            }
        }
        for table in &tables {
            if table.1 > si && table.2 < ei && !removed.contains(&table.0) {
                remove(table, &mut removed);
            }
        }

        let mut ops = Vec::new();
        if si == ei {
            if start.offset < end.offset {
                ops.push(Operation::DeleteText {
                    range: EditRange { start, end },
                });
            }
        } else {
            let start_len = paras[si].1;
            if start.offset < start_len {
                ops.push(Operation::DeleteText {
                    range: EditRange {
                        start,
                        end: Pos::new(start.node, start_len),
                    },
                });
            }
            for (id, len) in paras.iter().take(ei).skip(si + 1) {
                if *len > 0 && !gone.contains(id) {
                    ops.push(Operation::DeleteText {
                        range: EditRange {
                            start: Pos::new(*id, 0),
                            end: Pos::new(*id, *len),
                        },
                    });
                }
            }
            if end.offset > 0 {
                ops.push(Operation::DeleteText {
                    range: EditRange {
                        start: Pos::new(end.node, 0),
                        end,
                    },
                });
            }
        }
        for table in &removed {
            ops.extend(crate::docs::command::table::delete_table(*table));
        }
        let containers = self.paragraph_container_map();
        let mut anchor = start.node;
        let mut anchor_container = containers.get(&start.node).copied().unwrap_or(0);
        for (id, _) in paras.iter().take(ei + 1).skip(si + 1) {
            if gone.contains(id) {
                continue;
            }
            let container = containers.get(id).copied().unwrap_or(0);
            if container == anchor_container {
                ops.push(Operation::JoinParagraphs {
                    first: anchor,
                    second: *id,
                    properties: None,
                });
            } else {
                anchor = *id;
                anchor_container = container;
            }
        }
        Ok((ops, start))
    }

    fn selection_subranges(&self, start: Pos, end: Pos) -> Vec<(NodeId, u32, u32)> {
        if start.node == end.node {
            return if end.offset > start.offset {
                vec![(start.node, start.offset, end.offset)]
            } else {
                Vec::new()
            };
        }
        let paras = self.ordered_paragraphs();
        let (Some(si), Some(ei)) = (
            paras.iter().position(|(id, _)| *id == start.node),
            paras.iter().position(|(id, _)| *id == end.node),
        ) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let start_len = paras[si].1;
        if start.offset < start_len {
            out.push((start.node, start.offset, start_len));
        }
        for (id, len) in paras.iter().take(ei).skip(si + 1) {
            if *len > 0 {
                out.push((*id, 0, *len));
            }
        }
        if end.offset > 0 {
            out.push((end.node, 0, end.offset));
        }
        out
    }

    fn apply_run_format(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        delta: FormatDelta,
    ) -> Result<EditResult, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let ops = crate::docs::command::format::format_ranges(
            &self.selection_subranges(start, end),
            &delta,
        );
        if ops.is_empty() {
            return Err(to_js("empty selection".into()));
        }
        self.apply_action(ops).map_err(to_js)
    }

    fn apply_paragraph_props(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        f: impl Fn(&mut ParagraphProperties),
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props_as(
            start_node,
            start_offset,
            end_node,
            end_offset,
            HistoryKind::ParagraphFormatting,
            f,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_paragraph_props_as(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        kind: HistoryKind,
        f: impl Fn(&mut ParagraphProperties),
    ) -> Result<EditResult, JsValue> {
        self.apply_paragraph_props_after(
            Vec::new(),
            start_node,
            start_offset,
            end_node,
            end_offset,
            kind,
            f,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the selection is four arguments; splitting it into a struct here and \
                  nowhere else in this file would be the inconsistency"
    )]
    fn apply_paragraph_props_after(
        &mut self,
        leading: Vec<Operation>,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        kind: HistoryKind,
        f: impl Fn(&mut ParagraphProperties),
    ) -> Result<EditResult, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let selected = self.selected_properties(start, end);
        let ops = crate::docs::command::paragraph::set_properties(
            leading,
            selected,
            f,
            &mut |current, next| self.track_paragraph_change(current, next),
        )
        .map_err(to_js)?;
        self.apply_action_as(ops, kind).map_err(to_js)
    }

    fn cell_range_of(
        &self,
        anchor_node: &str,
        focus_node: &str,
    ) -> Result<(NodeId, &Table, CellRange), String> {
        let anchor = node_id_msg(anchor_node)?;
        let focus = node_id_msg(focus_node)?;
        let (anchor_table, anchor_cell) = locate_cell(&self.document, anchor)
            .ok_or_else(|| "the selection start is not in a table cell".to_owned())?;
        let (focus_table, focus_cell) = locate_cell(&self.document, focus)
            .ok_or_else(|| "the selection end is not in a table cell".to_owned())?;
        if anchor_table != focus_table {
            return Err(refused!(
                "table.selection-two-tables",
                "A cell selection has to stay inside one table."
            )
            .to_owned());
        }
        let table =
            find_table(&self.document, anchor_table).ok_or_else(|| "table not found".to_owned())?;
        let range = TableCellSelection::new(anchor_table, anchor_cell, focus_cell)
            .normalised(table)
            .map_err(|error| error.to_string())?;
        Ok((anchor_table, table, range))
    }

    fn apply_cell_props_range(
        &mut self,
        anchor_node: &str,
        focus_node: &str,
        f: impl Fn(&mut TableCellProperties),
    ) -> Result<EditResult, String> {
        let targets: Vec<(NodeId, TableCellProperties)> = {
            let (_, table, range) = self.cell_range_of(anchor_node, focus_node)?;
            range
                .cells()
                .iter()
                .filter_map(|id| {
                    cell_in_table(table, *id).map(|cell| (*id, cell.properties.clone()))
                })
                .collect()
        };
        if targets.is_empty() {
            return Err(refused!(
                "table.selection-no-cells",
                "This selection covers no table cells."
            )
            .to_owned());
        }
        self.apply_action(crate::docs::command::table::set_cell_properties(targets, f))
    }

    fn cell_props_of(&self, node: &str) -> Option<TableCellProperties> {
        let nid = NodeId::from_str(node).ok()?;
        let (_table, cell) = locate_cell(&self.document, nid)?;
        cell_properties(&self.document, cell)
    }

    fn apply_indent_props(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        f: impl Fn(&mut ParagraphProperties),
    ) -> Result<EditResult, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let selected: Vec<(NodeId, ParagraphProperties)> = {
            let by_id = ParagraphIndex::build(&self.document);
            self.paragraphs_in_selection(start, end)
                .into_iter()
                .filter(|node| !by_id.in_table_row(*node))
                .filter_map(|node| by_id.properties(node).map(|props| (node, props)))
                .collect()
        };
        if selected.is_empty() {
            return Err(to_js("no body paragraph in selection".into()));
        }
        let ops = crate::docs::command::paragraph::set_properties(
            Vec::new(),
            selected,
            f,
            &mut |current, next| self.track_paragraph_change(current, next),
        )
        .map_err(to_js)?;
        self.apply_action(ops).map_err(to_js)
    }

    fn continue_list_inner(&mut self, start_node: NodeId) -> Result<EditResult, String> {
        let ordered: Vec<NodeId> = self
            .ordered_paragraphs()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let ops =
            crate::docs::command::lists::continue_numbering(&self.document, &ordered, start_node)?;
        self.apply_action_caret_as(ops, Pos::new(start_node, 0), HistoryKind::ListFormatting)
    }

    fn fresh_block(
        &mut self,
        block: &BlockNode,
        report: &mut CloneReport,
    ) -> Result<BlockNode, String> {
        clone_block_with_fresh_ids(block, &mut self.edit_ids, report)
            .ok_or_else(|| "id space exhausted".to_string())
    }

    fn object_boxes(&self) -> Vec<ObjectBox> {
        self.resolve_object_boxes(false)
    }

    fn object_boxes_including_group_children(&self) -> Vec<ObjectBox> {
        self.resolve_object_boxes(true)
    }

    fn object_box_for_subject(&self, subject: NodeId) -> Option<ObjectBox> {
        self.object_boxes()
            .into_iter()
            .find(|object| object.subject == subject)
            .or_else(|| {
                self.object_boxes_including_group_children()
                    .into_iter()
                    .find(|object| object.subject == subject)
            })
    }

    fn resolve_object_boxes(&self, include_group_children: bool) -> Vec<ObjectBox> {
        let mut out = Vec::new();
        let object_nodes = self.object_nodes_by_paragraph();
        let index = ObjectIndex::build(&self.document);
        let mut grouped: HashMap<NodeId, usize> = HashMap::new();
        let mut claimed: HashMap<NodeId, ClaimedObjectNodes> = HashMap::new();
        for page in &self.painted_layout().pages {
            for &PlacedParagraph {
                id,
                lines,
                box_metrics,
                left,
                top,
            } in &placed_paragraphs(&page.placed)
            {
                let Some(nodes) = object_nodes.get(id) else {
                    continue;
                };
                let (img_nodes, tb_nodes, chart_nodes) =
                    (&nodes.images, &nodes.text_boxes, &nodes.charts);
                let directly = |node: NodeId| !nodes.wrapped.contains(&node);
                let content_x = left.raw() + box_metrics.indent_start.raw();
                let content_y = top.raw() + box_metrics.space_before.raw();
                let entry = claimed.entry(*id).or_insert_with(|| ClaimedObjectNodes {
                    images: vec![false; img_nodes.len()],
                    text_boxes: vec![false; tb_nodes.len()],
                    charts: vec![false; chart_nodes.len()],
                });
                for line in &lines.lines {
                    for image in &line.images {
                        let rect = Rect::new(
                            Point::new(
                                Twip(content_x + image.origin.x.raw()),
                                Twip(content_y + image.origin.y.raw()),
                            ),
                            image.size,
                        );
                        let pick = img_nodes
                            .iter()
                            .position(|node| node.media.as_deref() == Some(image.media.as_str()))
                            .filter(|i| !entry.images[*i])
                            .or_else(|| entry.images.iter().position(|used| !used));
                        if let Some(i) = pick {
                            entry.images[i] = true;
                            let found = &img_nodes[i];
                            let frame = index.frame(found.node);
                            let (kind, capabilities) = match found.embedded_kind {
                                Some(kind) => {
                                    (kind, ObjectCapabilities::inline_embedded_object(frame))
                                }
                                None => ("image", ObjectCapabilities::inline_image(frame)),
                            };
                            let capabilities = capabilities.in_text(directly(found.node));
                            out.push(ObjectBox {
                                root: found.node,
                                subject: found.node,
                                path: Vec::new(),
                                kind,
                                page: page.number,
                                rect,
                                rotation_60k: frame.rotation_60k,
                                anchored: false,
                                capabilities,
                            });
                        }
                    }
                    for chart in &line.charts {
                        let rect = Rect::new(
                            Point::new(
                                Twip(content_x + chart.origin.x.raw()),
                                Twip(content_y + chart.origin.y.raw()),
                            ),
                            chart.size,
                        );
                        if let Some(i) = entry.charts.iter().position(|used| !used) {
                            entry.charts[i] = true;
                            let frame = index.frame(chart_nodes[i]);
                            out.push(ObjectBox {
                                root: chart_nodes[i],
                                subject: chart_nodes[i],
                                path: Vec::new(),
                                kind: "chart",
                                page: page.number,
                                rect,
                                rotation_60k: frame.rotation_60k,
                                anchored: false,
                                capabilities: ObjectCapabilities::inline_embedded_object(frame)
                                    .in_text(directly(chart_nodes[i])),
                            });
                        }
                    }
                    for text_box in &line.text_boxes {
                        let rect = Rect::new(
                            Point::new(
                                Twip(content_x + text_box.origin.x.raw()),
                                Twip(content_y + text_box.origin.y.raw()),
                            ),
                            text_box.size,
                        );
                        if let Some(i) = entry.text_boxes.iter().position(|used| !used) {
                            entry.text_boxes[i] = true;
                            let frame = index.frame(tb_nodes[i]);
                            out.push(ObjectBox {
                                root: tb_nodes[i],
                                subject: tb_nodes[i],
                                path: Vec::new(),
                                kind: "textbox",
                                page: page.number,
                                rect,
                                rotation_60k: frame.rotation_60k,
                                anchored: false,
                                capabilities: ObjectCapabilities::inline_text_box(frame)
                                    .in_text(directly(tb_nodes[i])),
                            });
                        }
                    }
                }
            }
            for placed in &page.anchored {
                let Some(node) = placed.node else {
                    continue;
                };
                let has_anchor = index.floating.contains(&node);
                let group_ref = index.groups.get(&node).cloned();
                if !has_anchor && group_ref.is_none() {
                    continue;
                }
                let kind = match &placed.content {
                    AnchorContent::Image { .. } => "image",
                    AnchorContent::TextBox { .. } => "textbox",
                    AnchorContent::Rectangle { .. }
                    | AnchorContent::Ellipse { .. }
                    | AnchorContent::RoundedRectangle { .. }
                    | AnchorContent::Path { .. }
                    | AnchorContent::Line { .. } => "shape",
                    AnchorContent::Table { .. } => continue,
                    AnchorContent::Chart { .. } => "chart",
                };
                if let Some(reference) = group_ref {
                    let frame = index.frame(reference.root);
                    let subject_frame = index.frame(node);
                    if reference.leaf_count == 1 || include_group_children {
                        out.push(ObjectBox {
                            root: reference.root,
                            subject: node,
                            path: reference.path,
                            kind,
                            page: page.number,
                            rect: placed.rect,
                            rotation_60k: subject_frame.rotation_60k,
                            anchored: true,
                            capabilities: ObjectCapabilities::group_child(
                                kind,
                                ObjectFrame {
                                    handles: frame.handles,
                                    ..subject_frame
                                },
                            ),
                        });
                    } else if let Some(index) = grouped.get(&reference.root).copied() {
                        out[index].rect = union_rect(out[index].rect, placed.rect);
                    } else {
                        grouped.insert(reference.root, out.len());
                        out.push(ObjectBox {
                            root: reference.root,
                            subject: reference.root,
                            path: Vec::new(),
                            kind: "group",
                            page: page.number,
                            rect: placed.rect,
                            rotation_60k: frame.rotation_60k,
                            anchored: true,
                            capabilities: ObjectCapabilities::group_root(frame),
                        });
                    }
                } else {
                    let float_frame = index.frame(node);
                    out.push(ObjectBox {
                        root: node,
                        subject: node,
                        path: Vec::new(),
                        kind,
                        page: page.number,
                        rect: placed.rect,
                        rotation_60k: float_frame.rotation_60k,
                        anchored: true,
                        capabilities: ObjectCapabilities::floating(kind, float_frame),
                    });
                }
            }
        }
        out
    }

    fn commit_anchor(
        &mut self,
        object: NodeId,
        anchor: DrawingAnchor,
    ) -> Result<EditResult, JsValue> {
        self.apply_action_caret_as(
            vec![Operation::SetAnchor {
                object,
                anchor: Box::new(anchor),
            }],
            Pos::new(object, 0),
            HistoryKind::ObjectMove,
        )
        .map_err(to_js)
    }

    fn object_nodes_by_paragraph(&self) -> ObjectNodesByParagraph {
        let definitions = self.document.definitions();
        let mut out = HashMap::new();
        visit_paragraphs_all_surfaces(&self.document, &mut |paragraph| {
            let mut objects = ParagraphObjectNodes::default();
            collect_para_objects(&paragraph.inlines, definitions, &mut objects);
            if !objects.images.is_empty()
                || !objects.text_boxes.is_empty()
                || !objects.charts.is_empty()
            {
                out.insert(paragraph.id, objects);
            }
        });
        out
    }

    fn ensure_list(
        &mut self,
        numbered: bool,
    ) -> Result<(NumberingInstanceId, Vec<Operation>), String> {
        if let Some(id) = if numbered {
            self.numbered_list
        } else {
            self.bullet_list
        } {
            return Ok((id, Vec::new()));
        }
        let ids = &mut self.edit_ids;
        let (inst_id, install) =
            crate::docs::command::lists::new_definition(numbered, &mut || ids.next_id().ok())?;
        if numbered {
            self.numbered_list = Some(inst_id);
        } else {
            self.bullet_list = Some(inst_id);
        }
        Ok((inst_id, install))
    }

    fn toggle_numbered_list(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Result<EditResult, JsValue> {
        let (start, end) = self
            .order_endpoints(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let current = self.effective_numbering(start.node);
        let already = current.is_some_and(|n| self.is_numbered_reference(&n));
        let styled = self.styles_supplying_numbering();
        let (target, install) = if already {
            (None, Vec::new())
        } else if let Some(join) = self.adjacent_numbered_list(start.node, end.node) {
            (Some(join), Vec::new())
        } else {
            let ids = &mut self.edit_ids;
            let (instance, install) =
                crate::docs::command::lists::new_definition(true, &mut || ids.next_id().ok())
                    .map_err(to_js)?;
            (Some(NumberingRef { instance, level: 0 }), install)
        };
        self.apply_paragraph_props_after(
            install,
            start_node,
            start_offset,
            end_node,
            end_offset,
            HistoryKind::ListFormatting,
            move |p| set_list_numbering(p, target, &styled),
        )
    }

    fn is_numbered_reference(&self, reference: &NumberingRef) -> bool {
        self.checklist_state_of_instance(reference.instance)
            .is_none()
            && self.numbering_ordered(reference)
    }

    fn adjacent_numbered_list(&self, first: NodeId, last: NodeId) -> Option<NumberingRef> {
        let order = self.ordered_paragraphs_by_surface();
        let containers = self.paragraph_container_map();
        let at = order.iter().position(|(id, _, _)| *id == first)?;
        let to = order
            .iter()
            .position(|(id, _, _)| *id == last)
            .unwrap_or(at)
            .max(at);
        let (_, _, surface) = order[at];
        let container = containers.get(&first).copied();
        let numbered = |index: usize| -> Option<NumberingRef> {
            let (id, _, other) = *order.get(index)?;
            if other != surface || containers.get(&id).copied() != container {
                return None;
            }
            let reference = paragraph_properties(&self.document, id)?.numbering?;
            self.is_numbered_reference(&reference).then_some(reference)
        };
        at.checked_sub(1)
            .and_then(numbered)
            .or_else(|| numbered(to + 1))
    }

    fn list_format(&self, instance: NumberingInstanceId) -> Option<NumberFormat> {
        crate::docs::command::lists::number_format(&self.document, instance)
    }

    fn ensure_checklist(
        &mut self,
        checked: bool,
    ) -> Result<(NumberingInstanceId, Vec<Operation>), String> {
        if let Some(id) = if checked {
            self.checklist_checked
        } else {
            self.checklist_unchecked
        } {
            return Ok((id, Vec::new()));
        }
        let ids = &mut self.edit_ids;
        let (inst_id, install) = crate::docs::command::lists::install(
            (0..=8)
                .map(|level| checklist_level(checked, level))
                .collect(),
            &mut || ids.next_id().ok(),
        )?;
        if checked {
            self.checklist_checked = Some(inst_id);
        } else {
            self.checklist_unchecked = Some(inst_id);
        }
        Ok((inst_id, install))
    }

    fn checklist_state_of_instance(&self, instance: NumberingInstanceId) -> Option<bool> {
        let defs = self.document.definitions();
        let inst = defs.numbering.get(&instance)?;
        let abstract_num = defs.abstract_numbering.get(&inst.abstract_ref)?;
        let level = abstract_num.levels.first()?;
        if !matches!(level.num_fmt, Some(NumberFormat::Bullet)) {
            return None;
        }
        match level.lvl_text.as_deref().map(str::trim) {
            Some(CHECKBOX_UNCHECKED) => Some(false),
            Some(CHECKBOX_CHECKED_TICK | CHECKBOX_CHECKED_CROSS) => Some(true),
            _ => None,
        }
    }

    fn table_cell_anchor(
        &self,
        table: NodeId,
        row: u32,
        col: u32,
        forward: bool,
    ) -> Option<NodeId> {
        let t = find_table(&self.document, table)?;
        let (r, c) = TableGridMap::build(t).step(row as usize, col as usize, forward)?;
        t.rows
            .get(r)
            .and_then(|row| row.cells.get(c))
            .and_then(first_paragraph_of_cell)
    }

    fn style_id_by_name(&self, name: &str) -> Option<StyleId> {
        if name.is_empty() {
            return None;
        }
        self.document
            .definitions()
            .styles
            .iter()
            .find(|(_, style)| {
                style.kind == StyleKind::Paragraph && style.name.as_deref() == Some(name)
            })
            .map(|(id, _)| *id)
    }

    fn selected_properties(&self, start: Pos, end: Pos) -> Vec<(NodeId, ParagraphProperties)> {
        let by_id = ParagraphIndex::build(&self.document);
        self.paragraphs_in_selection(start, end)
            .into_iter()
            .filter_map(|node| by_id.properties(node).map(|props| (node, props)))
            .collect()
    }

    fn paragraphs_in_selection(&self, start: Pos, end: Pos) -> Vec<NodeId> {
        if start.node == end.node {
            return vec![start.node];
        }
        let paras = self.ordered_paragraphs();
        let (Some(si), Some(ei)) = (
            paras.iter().position(|(id, _)| *id == start.node),
            paras.iter().position(|(id, _)| *id == end.node),
        ) else {
            return Vec::new();
        };
        paras[si..=ei].iter().map(|(id, _)| *id).collect()
    }

    fn moved_caret(
        &self,
        nid: NodeId,
        offset: u32,
        dir: &str,
        goal_x: Option<Twip>,
    ) -> (NodeId, u32) {
        match dir {
            "up" | "down" => {
                let direction = if dir == "up" {
                    Direction::Up
                } else {
                    Direction::Down
                };
                let pos = self.view_pos(ModelPos::new(nid, offset));
                self.painted_snapshot()
                    .move_vertical(pos, direction, goal_x)
                    .map_or((nid, offset), |p| {
                        let p = self.edit_pos(p);
                        (p.node, p.offset)
                    })
            }
            "left" => {
                if offset > 0 {
                    let text = self.paragraph_text(nid);
                    (nid, prev_char_boundary(&text, offset as usize) as u32)
                } else {
                    let paras = self.ordered_paragraphs_by_surface();
                    match paras.iter().position(|(id, _, _)| *id == nid) {
                        Some(i) if i > 0 && paras[i - 1].2 == paras[i].2 => {
                            (paras[i - 1].0, paras[i - 1].1)
                        }
                        _ => (nid, offset),
                    }
                }
            }
            "right" => {
                let text = self.paragraph_text(nid);
                if (offset as usize) < text.len() {
                    (nid, next_char_boundary(&text, offset as usize) as u32)
                } else {
                    let paras = self.ordered_paragraphs_by_surface();
                    match paras.iter().position(|(id, _, _)| *id == nid) {
                        Some(i) if i + 1 < paras.len() && paras[i + 1].2 == paras[i].2 => {
                            (paras[i + 1].0, 0)
                        }
                        _ => (nid, offset),
                    }
                }
            }
            "lineStart" | "lineEnd" => self
                .painted_snapshot()
                .line_edge(self.view_pos(ModelPos::new(nid, offset)), dir == "lineEnd")
                .map_or((nid, offset), |p| {
                    let p = self.edit_pos(p);
                    (p.node, p.offset)
                }),
            "wordRight" => {
                let text = self.paragraph_text(nid);
                match next_word_boundary(&text, offset as usize) {
                    Some(o) => (nid, o as u32),
                    None => self.moved_caret(nid, offset.max(text.len() as u32), "right", None),
                }
            }
            "wordLeft" => {
                let text = self.paragraph_text(nid);
                match prev_word_boundary(&text, offset as usize) {
                    Some(o) => (nid, o as u32),
                    None if offset == 0 => self.moved_caret(nid, 0, "left", None),
                    None => (nid, 0),
                }
            }
            "paragraphUp" => {
                let paras = self.ordered_paragraphs_by_surface();
                match paras.iter().position(|(id, _, _)| *id == nid) {
                    Some(_) if offset > 0 => (nid, 0),
                    Some(i) if i > 0 && paras[i - 1].2 == paras[i].2 => (paras[i - 1].0, 0),
                    _ => (nid, 0),
                }
            }
            "paragraphDown" => {
                let paras = self.ordered_paragraphs_by_surface();
                match paras.iter().position(|(id, _, _)| *id == nid) {
                    Some(i) if i + 1 < paras.len() && paras[i + 1].2 == paras[i].2 => {
                        (paras[i + 1].0, 0)
                    }
                    Some(i) => (nid, paras[i].1),
                    None => (nid, offset),
                }
            }
            _ => (nid, offset),
        }
    }

    fn painted_layout(&self) -> &PaginatedLayout {
        self.markup_layout
            .as_ref()
            .unwrap_or_else(|| self.layout.resident())
    }

    fn body_page_at(&self, index: usize) -> Option<&Page> {
        match self.markup_layout.as_ref() {
            Some(markup) => markup.pages.get(index),
            None => self.layout.page_at(index),
        }
    }

    fn ensure_page_resident(&mut self, index: u32) -> bool {
        if self.markup_layout.is_some() {
            return false;
        }
        self.layout
            .ensure_resident(&self.document, &self.shaper, index as usize)
    }

    fn painted_snapshot(&self) -> LayoutSnapshot<'_> {
        LayoutSnapshot::new(self.painted_layout())
    }

    fn view_pos(&self, pos: ModelPos) -> ModelPos {
        if self.markup_layout.is_none() {
            return pos;
        }
        let Some(paragraph) = find_paragraph_any(&self.document, pos.node) else {
            return pos;
        };
        let mut segments = Vec::new();
        review_segments(
            &NoteAnchorLengths::of(&self.document),
            &paragraph.inlines,
            false,
            &mut segments,
        );
        ModelPos::new(pos.node, editing_to_markup_offset(&segments, pos.offset))
    }

    fn edit_pos(&self, pos: ModelPos) -> ModelPos {
        if self.markup_layout.is_none() {
            return pos;
        }
        let Some(paragraph) = find_paragraph_any(&self.document, pos.node) else {
            return pos;
        };
        let mut segments = Vec::new();
        review_segments(
            &NoteAnchorLengths::of(&self.document),
            &paragraph.inlines,
            false,
            &mut segments,
        );
        ModelPos::new(pos.node, markup_to_editing_offset(&segments, pos.offset))
    }

    fn render_page_of(&self, index: u32) -> Result<&Page, String> {
        let total = self.page_count();
        if index >= total {
            return Err(format!("page index {index} out of range (0..{total})"));
        }
        self.body_page_at(index as usize).ok_or_else(|| {
            format!("page {index} of {total} is not resident; the page window was not moved to it")
        })
    }

    fn page_box(&self, page: &Page) -> Size {
        if self.layout_view.is_reflow() {
            return page.page_size;
        }
        self.document
            .definitions()
            .sections
            .iter()
            .find(|s| s.id == page.section)
            .map_or(self.default_config.page_size, |s| {
                Size::new(
                    Twip(s.page_size.width_twips),
                    Twip(s.page_size.height_twips),
                )
            })
    }

    fn copy_text_inner(&self, range: ModelRange) -> String {
        let mut nodes: Vec<(NodeId, String)> = Vec::new();
        collect_block_text_all_surfaces(&self.document, &mut nodes);

        let start = nodes.iter().position(|(id, _)| *id == range.start.node);
        let end = nodes.iter().position(|(id, _)| *id == range.end.node);
        let (Some(mut si), Some(mut ei)) = (start, end) else {
            return String::new();
        };
        let (mut so, mut eo) = (range.start.offset as usize, range.end.offset as usize);
        if si > ei || (si == ei && so > eo) {
            std::mem::swap(&mut si, &mut ei);
            std::mem::swap(&mut so, &mut eo);
        }

        if si == ei {
            return slice_bytes(&nodes[si].1, so, eo);
        }
        let mut parts = Vec::with_capacity(ei - si + 1);
        parts.push(slice_bytes(&nodes[si].1, so, nodes[si].1.len()));
        for (_, text) in &nodes[si + 1..ei] {
            parts.push(text.clone());
        }
        parts.push(slice_bytes(&nodes[ei].1, 0, eo));
        parts.join("\n")
    }

    fn copy_rich_runs_inner(&self, range: ModelRange) -> Vec<ClipboardRun> {
        let mut nodes: Vec<(NodeId, String)> = Vec::new();
        collect_block_text_all_surfaces(&self.document, &mut nodes);

        let start = nodes.iter().position(|(id, _)| *id == range.start.node);
        let end = nodes.iter().position(|(id, _)| *id == range.end.node);
        let (Some(mut si), Some(mut ei)) = (start, end) else {
            return Vec::new();
        };
        let (mut so, mut eo) = (range.start.offset as usize, range.end.offset as usize);
        if si > ei || (si == ei && so > eo) {
            std::mem::swap(&mut si, &mut ei);
            std::mem::swap(&mut so, &mut eo);
        }

        let mut out = Vec::new();
        let by_id = ParagraphIndex::build(&self.document);
        let notes = NoteAnchorLengths::of(&self.document);
        for (idx, (node, text)) in nodes.iter().enumerate().take(ei + 1).skip(si) {
            if idx > si {
                out.push(ClipboardRun {
                    paragraph_break: true,
                    ..ClipboardRun::default()
                });
            }
            let (node, full_len) = (*node, text.len());
            let lo = if idx == si { so } else { 0 };
            let hi = if idx == ei { eo } else { full_len };
            if lo >= hi {
                continue;
            }
            let Some(paragraph) = by_id.paragraph(node) else {
                continue;
            };
            paragraph_rich_runs(&notes, paragraph, lo as u32, hi as u32, &mut out);
        }
        out
    }
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TableOverflowJson {
    table: String,
    top_twip: i32,
    height_twip: i32,
    scroll_width_twip: i32,
    viewport_twip: i32,
    offset_twip: i32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct LayoutViewJson {
    reflow: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_width_twip: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tile_height_twip: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gutter_twip: Option<i32>,
    approximations: Vec<String>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FormattingMarksPatch {
    all: Option<bool>,
    paragraph: Option<bool>,
    tab: Option<bool>,
    space: Option<bool>,
    line_break: Option<bool>,
    page_break: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_present")]
    color: Option<Option<String>>,
}

fn deserialize_present<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: serde::Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    T::deserialize(deserializer).map(Some)
}

fn formatting_marks_json(marks: FormattingMarks) -> String {
    let color = marks
        .color
        .map(|c| format!("\"#{:02x}{:02x}{:02x}{:02x}\"", c.r, c.g, c.b, c.a));
    format!(
        "{{\"paragraph\":{},\"tab\":{},\"space\":{},\"lineBreak\":{},\"pageBreak\":{},\
         \"color\":{},\"any\":{}}}",
        marks.paragraph,
        marks.tab,
        marks.space,
        marks.line_break,
        marks.page_break,
        color.as_deref().unwrap_or("null"),
        !marks.is_empty(),
    )
}

fn parse_paint_color(text: &str) -> Result<PaintColor, String> {
    let digits = text
        .strip_prefix('#')
        .ok_or_else(|| format!("formatting marks: colour {text:?} must start with '#'"))?;
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16);
    let (r, g, b, a) = match digits.len() {
        6 | 8 => {
            let r = channel(0);
            let g = channel(2);
            let b = channel(4);
            let a = if digits.len() == 8 {
                channel(6)
            } else {
                Ok(255)
            };
            match (r, g, b, a) {
                (Ok(r), Ok(g), Ok(b), Ok(a)) => (r, g, b, a),
                _ => {
                    return Err(format!(
                        "formatting marks: colour {text:?} is not hexadecimal"
                    ));
                }
            }
        }
        _ => {
            return Err(format!(
                "formatting marks: colour {text:?} must be #rrggbb or #rrggbbaa"
            ));
        }
    };
    Ok(PaintColor { r, g, b, a })
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ListSettingsJson {
    #[serde(default)]
    level: u8,
    format: String,
    text: String,
    start: u16,
    aligned_at: i32,
    text_indent: i32,
    suffix: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageSetupJson {
    section: String,
    page_size: SectionPageSize,
    page_margins: PageMargins,
    orientation: Option<PageOrientation>,
    #[serde(default)]
    columns: Option<SectionColumns>,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PageSetupSectionsJson {
    current: String,
    sections: Vec<PageSetupJson>,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DropCapJson {
    mode: String,
    lines: u32,
}

fn drop_cap_size_half_points(lines: u8) -> u32 {
    u32::from(lines) * 39
}

fn drop_cap_cut(text: &str) -> Result<u32, String> {
    let mut chars = text.chars();
    let first = chars.next().ok_or_else(|| {
        refused!(
            "dropcap.paragraph-empty",
            "An empty paragraph has no first letter to drop."
        )
        .to_string()
    })?;
    if chars.next().is_none() {
        return Err(refused!(
            "dropcap.paragraph-too-short",
            "A one-character paragraph has no text left to wrap beside a drop cap."
        )
        .to_string());
    }
    u32::try_from(first.len_utf8()).map_err(|_| "initial too long to address".to_string())
}

fn drop_cap_frame(mode: DropCapMode, lines: u8) -> DropCapFrame {
    DropCapFrame {
        mode,
        lines,
        wrap: Some(FrameWrap::Around),
        horizontal_anchor: Some(FrameHorizontalAnchor::Text),
        vertical_anchor: Some(FrameVerticalAnchor::Text),
        horizontal_alignment: Some(FrameHorizontalAlignment::Left),
        vertical_alignment: Some(FrameVerticalAlignment::Top),
        horizontal_position_twips: None,
        vertical_position_twips: None,
        horizontal_space_twips: Some(90),
        vertical_space_twips: Some(0),
    }
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct WatermarkJson {
    section: String,
    kind: String,
    #[serde(default)]
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size_half_points: Option<u32>,
    #[serde(default)]
    color: String,
    #[serde(default)]
    bold: bool,
    #[serde(default)]
    italic: bool,
    #[serde(default)]
    layout: String,
    #[serde(default)]
    semi_transparent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    media: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scale_percent: Option<u32>,
    #[serde(default)]
    washout: bool,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct LineNumberingJson {
    section: String,
    #[serde(default)]
    count_by: Option<i32>,
    #[serde(default)]
    start: Option<i32>,
    #[serde(default)]
    distance: Option<i32>,
    #[serde(default)]
    restart: Option<LineNumberRestart>,
    #[serde(default)]
    suppressed: bool,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SectionLayoutJson {
    section: String,
    #[serde(default)]
    vertical_alignment: Option<PageVerticalAlignment>,
    #[serde(default)]
    page_number_format: Option<NumberFormat>,
    #[serde(default)]
    page_number_start: Option<i32>,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SectionLayoutSectionsJson {
    current: String,
    sections: Vec<SectionLayoutJson>,
}

#[cfg(test)]
fn default_section_columns() -> SectionColumns {
    crate::docs::command::sections::single_column()
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct TablePropertiesPatch {
    alignment: Option<String>,
    table_width_twips: Option<i32>,
    table_indent_twips: Option<i32>,
    fixed_layout: Option<bool>,
    header_row: Option<bool>,
    column_width_twips: Option<i32>,
    row_height_twips: Option<i32>,
    row_height_rule: Option<String>,
    cell_margin_twips: Option<i32>,
    cell_spacing_twips: Option<i32>,
    caption: Option<String>,
    description: Option<String>,
}

impl TablePropertiesPatch {
    fn is_empty(&self) -> bool {
        self.alignment.is_none()
            && self.table_width_twips.is_none()
            && self.table_indent_twips.is_none()
            && self.fixed_layout.is_none()
            && self.header_row.is_none()
            && self.column_width_twips.is_none()
            && self.row_height_twips.is_none()
            && self.row_height_rule.is_none()
            && self.cell_margin_twips.is_none()
            && self.cell_spacing_twips.is_none()
            && self.caption.is_none()
            && self.description.is_none()
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ClipboardRun {
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    underline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    underline_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    underline_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    strike: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size_half_points: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    highlight: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vert_align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    href: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    paragraph_break: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct StructuredClipboard {
    blocks: Vec<BlockNode>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExternalFragment {
    #[serde(default)]
    blocks: Vec<ExternalBlock>,
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum ExternalBlock {
    Paragraph {
        #[serde(default)]
        runs: Vec<ClipboardRun>,
        #[serde(default)]
        list: Option<ExternalList>,
        #[serde(default)]
        heading: Option<u8>,
    },
    Table {
        #[serde(default)]
        rows: Vec<Vec<ExternalCell>>,
    },
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExternalList {
    #[serde(default)]
    ordered: bool,
    #[serde(default)]
    level: u8,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExternalCell {
    #[serde(default)]
    blocks: Vec<ExternalBlock>,
}

fn paragraph_rich_runs(
    notes: &NoteAnchorLengths,
    paragraph: &Paragraph,
    lo: u32,
    hi: u32,
    out: &mut Vec<ClipboardRun>,
) {
    let full_text = node_plain_text(&paragraph.inlines);
    let mut offset = 0u32;
    walk_inlines_rich(
        notes,
        &paragraph.inlines,
        None,
        &mut offset,
        lo,
        hi,
        &full_text,
        out,
    );
}

#[allow(clippy::too_many_arguments)]
fn walk_inlines_rich(
    notes: &NoteAnchorLengths,
    inlines: &[InlineNode],
    href: Option<&str>,
    offset: &mut u32,
    lo: u32,
    hi: u32,
    full_text: &str,
    out: &mut Vec<ClipboardRun>,
) {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => {
                let start = *offset;
                let end = start.saturating_add(run.text.len() as u32);
                *offset = end;
                let (a, b) = (start.max(lo), end.min(hi));
                if a < b {
                    let text = slice_bytes(&run.text, (a - start) as usize, (b - start) as usize);
                    out.push(clipboard_run_from(run, href, text));
                }
            }
            InlineNode::Hyperlink(link) => {
                let href = hyperlink_href(&link.target);
                walk_inlines_rich(
                    notes,
                    &link.inlines,
                    Some(&href),
                    offset,
                    lo,
                    hi,
                    full_text,
                    out,
                );
            }
            InlineNode::Revision(revision)
                if revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup) =>
            {
                walk_inlines_rich(
                    notes,
                    &revision.inlines,
                    href,
                    offset,
                    lo,
                    hi,
                    full_text,
                    out,
                );
            }
            InlineNode::Revision(_) => {}
            InlineNode::Sdt(sdt) => {
                walk_inlines_rich(notes, &sdt.inlines, href, offset, lo, hi, full_text, out);
            }
            other => {
                let start = *offset;
                let end = start.saturating_add(inline_anchor_len(notes, other));
                *offset = end;
                let (a, b) = (start.max(lo), end.min(hi));
                if a < b {
                    let text = slice_bytes(full_text, a as usize, b as usize);
                    if !text.is_empty() {
                        out.push(ClipboardRun {
                            text,
                            ..ClipboardRun::default()
                        });
                    }
                }
            }
        }
    }
}

fn clipboard_run_from(run: &Run, href: Option<&str>, text: String) -> ClipboardRun {
    let props = &run.properties;
    ClipboardRun {
        text,
        bold: props.bold,
        italic: props.italic,
        underline: props.underline,
        underline_style: props.underline_style.map(underline_style_name),
        underline_color: props
            .underline_color
            .map(|c| format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)),
        strike: props.strike,
        size_half_points: props.size_half_points,
        color: match &props.color {
            Some(Color::Rgb(c)) => Some(format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)),
            _ => None,
        },
        highlight: props.highlight.map(highlight_name),
        vert_align: match props.vertical_alignment {
            Some(VerticalAlignment::Superscript) => Some("super".to_string()),
            Some(VerticalAlignment::Subscript) => Some("sub".to_string()),
            _ => None,
        },
        font: match &props.font_ref {
            Some(FontRef::Named(FontName { name })) => Some(name.clone()),
            _ => None,
        },
        href: href.map(str::to_string),
        paragraph_break: false,
    }
}

fn hyperlink_href(target: &HyperlinkTarget) -> String {
    match target {
        HyperlinkTarget::External(external) => external.url.clone(),
        HyperlinkTarget::Internal(internal) => format!("#{}", internal.anchor),
    }
}

fn highlight_name(color: HighlightColor) -> String {
    match color {
        HighlightColor::None => "none",
        HighlightColor::Black => "black",
        HighlightColor::Blue => "blue",
        HighlightColor::Cyan => "cyan",
        HighlightColor::DarkBlue => "darkblue",
        HighlightColor::DarkCyan => "darkcyan",
        HighlightColor::DarkGray => "darkgray",
        HighlightColor::DarkGreen => "darkgreen",
        HighlightColor::DarkMagenta => "darkmagenta",
        HighlightColor::DarkRed => "darkred",
        HighlightColor::DarkYellow => "darkyellow",
        HighlightColor::Green => "green",
        HighlightColor::LightGray => "lightgray",
        HighlightColor::Magenta => "magenta",
        HighlightColor::Red => "red",
        HighlightColor::White => "white",
        HighlightColor::Yellow => "yellow",
    }
    .to_string()
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct GroupObjectRef {
    root: NodeId,
    path: Vec<u32>,
    leaf_count: usize,
}

fn body_group_object_ref(blocks: &[BlockNode], node: NodeId) -> Option<GroupObjectRef> {
    let mut found = None;
    visit_group_refs_in_blocks(blocks, &mut |id, reference| {
        note_carrier_visit();
        if id == node {
            found = Some(reference());
            true
        } else {
            false
        }
    });
    found
}

fn visit_group_refs_in_blocks(
    blocks: &[BlockNode],
    visit: &mut dyn FnMut(NodeId, &dyn Fn() -> GroupObjectRef) -> bool,
) -> bool {
    fn leaf_count(children: &[GroupChild]) -> usize {
        children
            .iter()
            .map(|child| match child {
                GroupChild::Group(group) => leaf_count(&group.children),
                GroupChild::Picture(_) | GroupChild::TextBox(_) | GroupChild::Shape(_) => 1,
            })
            .sum()
    }

    fn children(
        root: NodeId,
        leaves: usize,
        kids: &[GroupChild],
        path: &mut Vec<u32>,
        visit: &mut dyn FnMut(NodeId, &dyn Fn() -> GroupObjectRef) -> bool,
    ) -> bool {
        for (index, child) in kids.iter().enumerate() {
            let Ok(index) = u32::try_from(index) else {
                return false;
            };
            path.push(index);
            let id = match child {
                GroupChild::Picture(picture) => picture.id,
                GroupChild::TextBox(text_box) => text_box.id,
                GroupChild::Shape(shape) => shape.id,
                GroupChild::Group(group) => group.id,
            };
            let matched = {
                let at: &[u32] = path;
                visit(id, &|| GroupObjectRef {
                    root,
                    path: at.to_vec(),
                    leaf_count: leaves,
                })
            };
            let stop = matched
                || match child {
                    GroupChild::Group(group) => {
                        children(root, leaves, &group.children, path, visit)
                    }
                    GroupChild::Picture(_) | GroupChild::TextBox(_) | GroupChild::Shape(_) => false,
                };
            if stop {
                return true;
            }
            path.pop();
        }
        false
    }

    fn in_inlines(
        inlines: &[InlineNode],
        visit: &mut dyn FnMut(NodeId, &dyn Fn() -> GroupObjectRef) -> bool,
    ) -> bool {
        for inline in inlines {
            let stop = match inline {
                InlineNode::Group(group) => {
                    let leaves = leaf_count(&group.children);
                    visit(group.id, &|| GroupObjectRef {
                        root: group.id,
                        path: Vec::new(),
                        leaf_count: leaves,
                    }) || children(group.id, leaves, &group.children, &mut Vec::new(), visit)
                }
                InlineNode::Hyperlink(link) => in_inlines(&link.inlines, visit),
                InlineNode::Field(field) => in_inlines(&field.inlines, visit),
                InlineNode::Revision(revision) => in_inlines(&revision.inlines, visit),
                InlineNode::Sdt(sdt) => in_inlines(&sdt.inlines, visit),
                InlineNode::TextBox(text_box) => {
                    visit_group_refs_in_blocks(&text_box.blocks, visit)
                }
                _ => false,
            };
            if stop {
                return true;
            }
        }
        false
    }

    for block in blocks {
        let stop = match block {
            BlockNode::Paragraph(paragraph) => in_inlines(&paragraph.inlines, visit),
            BlockNode::Table(table) => table.rows.iter().any(|row| {
                row.cells
                    .iter()
                    .any(|cell| visit_group_refs_in_blocks(&cell.blocks, visit))
            }),
            BlockNode::Sdt(sdt) => visit_group_refs_in_blocks(&sdt.blocks, visit),
            BlockNode::AltChunk(_) => false,
        };
        if stop {
            return true;
        }
    }
    false
}

fn collect_text_box_text(inlines: &[InlineNode], out: &mut Vec<(NodeId, String)>) {
    for inline in inlines {
        match inline_descent(inline) {
            InlineDescent::Inlines(nested) => collect_text_box_text(nested, out),
            InlineDescent::Blocks(blocks) => collect_block_text(blocks, out),
            InlineDescent::Group(children) => {
                group_block_stories(children, &mut |blocks| collect_block_text(blocks, out));
            }
            InlineDescent::Leaf => {}
        }
    }
}

fn move_group_child_in_inlines(
    inlines: &mut [InlineNode],
    child: NodeId,
    dx_emu: f64,
    dy_emu: f64,
) -> bool {
    for inline in inlines {
        match inline {
            InlineNode::Group(group) => {
                if move_child_in_group(group, child, dx_emu, dy_emu) {
                    return true;
                }
            }
            other => {
                if let Some(nested) = contained_inlines_mut(other)
                    && move_group_child_in_inlines(nested, child, dx_emu, dy_emu)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn move_child_in_group(
    group: &mut WordprocessingGroup,
    child: NodeId,
    dx_emu: f64,
    dy_emu: f64,
) -> bool {
    let (sx, sy) = child_space_scale(&group.transform);
    let (dx, dy) = (dx_emu * sx, dy_emu * sy);
    for entry in &mut group.children {
        match entry {
            GroupChild::Picture(picture) if picture.id == child => {
                picture.offset = shifted(picture.offset, dx, dy);
                return true;
            }
            GroupChild::TextBox(text_box) if text_box.id == child => {
                text_box.offset = shifted(text_box.offset, dx, dy);
                return true;
            }
            GroupChild::Shape(shape) if shape.id == child => {
                shape.offset = shifted(shape.offset, dx, dy);
                return true;
            }
            GroupChild::Group(nested) if nested.id == child => {
                nested.transform.offset = shifted(nested.transform.offset, dx, dy);
                return true;
            }
            GroupChild::Group(nested) => {
                if move_child_in_group(nested, child, dx, dy) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn child_space_scale(transform: &GroupTransform) -> (f64, f64) {
    let axis = |child: i64, parent: i64| {
        if child > 0 && parent > 0 {
            child as f64 / parent as f64
        } else {
            1.0
        }
    };
    (
        axis(transform.child_extent.width_emu, transform.extent.width_emu),
        axis(
            transform.child_extent.height_emu,
            transform.extent.height_emu,
        ),
    )
}

fn shifted(point: PointEmu, dx: f64, dy: f64) -> PointEmu {
    PointEmu {
        x_emu: ((point.x_emu as f64 + dx).round() as i64).clamp(-MAX_EMU, MAX_EMU),
        y_emu: ((point.y_emu as f64 + dy).round() as i64).clamp(-MAX_EMU, MAX_EMU),
    }
}

fn paragraph_holds_group_child(paragraph: &Paragraph, node: NodeId) -> bool {
    fn in_inlines(inlines: &[InlineNode], node: NodeId) -> bool {
        inlines.iter().any(|inline| match inline {
            InlineNode::Group(group) => group_holds(group, node),
            other => contained_inlines(other).is_some_and(|nested| in_inlines(nested, node)),
        })
    }
    fn group_holds(group: &WordprocessingGroup, node: NodeId) -> bool {
        group.children.iter().any(|child| match child {
            GroupChild::Picture(picture) => picture.id == node,
            GroupChild::TextBox(text_box) => text_box.id == node,
            GroupChild::Shape(shape) => shape.id == node,
            GroupChild::Group(nested) => nested.id == node || group_holds(nested, node),
        })
    }
    in_inlines(&paragraph.inlines, node)
}

fn visit_paragraphs_in(document: &Document, visit: &mut impl FnMut(&Paragraph)) {
    fn walk(blocks: &[BlockNode], visit: &mut impl FnMut(&Paragraph)) {
        for block in blocks {
            match block {
                BlockNode::Paragraph(paragraph) => visit(paragraph),
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            walk(&cell.blocks, visit);
                        }
                    }
                }
                BlockNode::Sdt(sdt) => walk(&sdt.blocks, visit),
                BlockNode::AltChunk(_) => {}
            }
        }
    }
    for blocks in surface_block_lists(document) {
        walk(blocks, visit);
    }
}

fn toggle_checkbox_in_inlines(inlines: &mut [InlineNode], sdt: NodeId, want: bool) -> bool {
    for inline in inlines {
        match inline {
            InlineNode::Field(field) if field.id == sdt => {
                let Some(form) = field.form.as_mut() else {
                    return false;
                };
                let FormFieldKind::CheckBox(checkbox) = &mut form.kind else {
                    return false;
                };
                checkbox.checked = Some(want);
                return true;
            }
            InlineNode::Sdt(node) if node.id == sdt => {
                let Some(SdtControlData::Checkbox(checkbox)) = node.properties.data.as_mut() else {
                    return false;
                };
                checkbox.checked = want;
                let symbol = if want {
                    checkbox.checked_state.clone()
                } else {
                    checkbox.unchecked_state.clone()
                };
                let Some(glyph) = symbol.as_ref().and_then(checkbox_glyph) else {
                    return false;
                };
                rewrite_checkbox_content(
                    &mut node.inlines,
                    glyph,
                    symbol.as_ref().and_then(|s| s.font.as_deref()),
                );
                return true;
            }
            InlineNode::Sdt(node) => {
                if toggle_checkbox_in_inlines(&mut node.inlines, sdt, want) {
                    return true;
                }
            }
            InlineNode::Hyperlink(link) => {
                if toggle_checkbox_in_inlines(&mut link.inlines, sdt, want) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn checkbox_at_offset(
    inlines: &[InlineNode],
    offset: u32,
    seen: &mut u32,
) -> Option<(NodeId, SdtCheckbox)> {
    for inline in inlines {
        let start = *seen;
        let length = node_plain_text(core::slice::from_ref(inline)).len() as u32;
        let end = start.saturating_add(length);
        match inline {
            InlineNode::Field(field) => {
                if let Some(form) = field.form.as_ref()
                    && let FormFieldKind::CheckBox(checkbox) = &form.kind
                    && offset >= start
                    && offset <= end
                {
                    return Some((field.id, legacy_as_sdt_checkbox(checkbox)));
                }
            }
            InlineNode::Sdt(sdt) => {
                if let Some(SdtControlData::Checkbox(checkbox)) = sdt.properties.data.as_ref()
                    && offset >= start
                    && offset <= end
                {
                    return Some((sdt.id, checkbox.clone()));
                }
                let mut inner = start;
                if let Some(found) = checkbox_at_offset(&sdt.inlines, offset, &mut inner) {
                    *seen = end;
                    return Some(found);
                }
            }
            InlineNode::Hyperlink(link) => {
                let mut inner = start;
                if let Some(found) = checkbox_at_offset(&link.inlines, offset, &mut inner) {
                    *seen = end;
                    return Some(found);
                }
            }
            _ => {}
        }
        *seen = end;
    }
    None
}

fn find_checkbox_containing(inlines: &[InlineNode], node: NodeId) -> Option<(NodeId, SdtCheckbox)> {
    for inline in inlines {
        match inline {
            InlineNode::Field(field) => {
                if let Some(form) = field.form.as_ref()
                    && let FormFieldKind::CheckBox(checkbox) = &form.kind
                    && (field.id == node || inlines_contain_node(&field.inlines, node))
                {
                    return Some((field.id, legacy_as_sdt_checkbox(checkbox)));
                }
            }
            InlineNode::Sdt(sdt) => {
                if let Some(SdtControlData::Checkbox(checkbox)) = sdt.properties.data.as_ref()
                    && (sdt.id == node || inlines_contain_node(&sdt.inlines, node))
                {
                    return Some((sdt.id, checkbox.clone()));
                }
                if let Some(found) = find_checkbox_containing(&sdt.inlines, node) {
                    return Some(found);
                }
            }
            InlineNode::Hyperlink(link) => {
                if let Some(found) = find_checkbox_containing(&link.inlines, node) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn inlines_contain_node(inlines: &[InlineNode], node: NodeId) -> bool {
    inlines.iter().any(|inline| match inline {
        InlineNode::Run(run) => run.id == node,
        InlineNode::Symbol(symbol) => symbol.id == node,
        InlineNode::Sdt(sdt) => sdt.id == node || inlines_contain_node(&sdt.inlines, node),
        InlineNode::Field(field) => field.id == node || inlines_contain_node(&field.inlines, node),
        InlineNode::Hyperlink(link) => inlines_contain_node(&link.inlines, node),
        _ => false,
    })
}

#[must_use]
fn damage_of(ops: &[Operation]) -> DirtySet {
    if ops
        .iter()
        .any(|op| matches!(op, Operation::SetDocumentBackground { .. }))
    {
        return DirtySet::everything();
    }
    let mut nodes = Vec::with_capacity(ops.len());
    for op in ops {
        let node = match op {
            Operation::InsertText { at, .. } => at.node,
            Operation::DeleteText { range } if range.start.node == range.end.node => {
                range.start.node
            }
            Operation::SetInlines { node, .. } => *node,
            _ => return DirtySet::new(),
        };
        nodes.push(node);
    }
    DirtySet::complete(nodes)
}

fn operation_paragraphs(op: &Operation) -> Option<Vec<NodeId>> {
    match op {
        Operation::InsertText { at, .. }
        | Operation::SplitParagraph { at, .. }
        | Operation::InsertInlineObject { at, .. } => Some(vec![at.node]),
        Operation::DeleteText { range }
        | Operation::FormatText { range, .. }
        | Operation::ClearFormatting { range }
        | Operation::SetHyperlink { range, .. } => Some(vec![range.start.node, range.end.node]),
        Operation::SetInlines { node, .. } | Operation::SetParagraphProperties { node, .. } => {
            Some(vec![*node])
        }
        Operation::JoinParagraphs { first, second, .. } => Some(vec![*first, *second]),
        _ => None,
    }
}

fn body_section_of(document: &Document, paragraph: NodeId) -> Option<SectionId> {
    fn holds(block: &BlockNode, paragraph: NodeId) -> bool {
        match block {
            BlockNode::Paragraph(candidate) => candidate.id == paragraph,
            BlockNode::Table(table) => table.rows.iter().any(|row| {
                row.cells
                    .iter()
                    .any(|cell| cell.blocks.iter().any(|block| holds(block, paragraph)))
            }),
            BlockNode::Sdt(sdt) => sdt.blocks.iter().any(|block| holds(block, paragraph)),
            BlockNode::AltChunk(_) => false,
        }
    }
    let body = document.body();
    let index = body.iter().position(|block| holds(block, paragraph))?;
    body[index..]
        .iter()
        .find_map(|block| match block {
            BlockNode::Paragraph(candidate) => candidate.properties.section_break,
            _ => None,
        })
        .or_else(|| {
            document
                .definitions()
                .sections
                .last()
                .map(|boundary| boundary.id)
        })
}

fn operation_write_position(op: &Operation) -> Option<(NodeId, u32)> {
    match op {
        Operation::InsertText { at, .. } => Some((at.node, at.offset)),
        Operation::DeleteText { range }
        | Operation::FormatText { range, .. }
        | Operation::ClearFormatting { range }
        | Operation::SetHyperlink { range, .. } => Some((range.start.node, range.start.offset)),
        Operation::SetInlines { node, .. } | Operation::SetParagraphProperties { node, .. } => {
            Some((*node, 0))
        }
        _ => None,
    }
}

fn text_form_field_at_offset(inlines: &[InlineNode], offset: u32, seen: &mut u32) -> bool {
    for inline in inlines {
        let start = *seen;
        let length = node_plain_text(core::slice::from_ref(inline)).len() as u32;
        let end = start.saturating_add(length);
        match inline {
            InlineNode::Field(field) => {
                let fillable = field.form.as_ref().is_some_and(|form| {
                    matches!(form.kind, FormFieldKind::TextInput(_)) && form.enabled.unwrap_or(true)
                });
                if fillable && offset >= start && offset <= end {
                    return true;
                }
                let mut inner = start;
                if text_form_field_at_offset(&field.inlines, offset, &mut inner) {
                    return true;
                }
            }
            InlineNode::Sdt(sdt) => {
                let mut inner = start;
                if text_form_field_at_offset(&sdt.inlines, offset, &mut inner) {
                    return true;
                }
            }
            InlineNode::Hyperlink(link) => {
                let mut inner = start;
                if text_form_field_at_offset(&link.inlines, offset, &mut inner) {
                    return true;
                }
            }
            _ => {}
        }
        *seen = end;
    }
    false
}

fn legacy_as_sdt_checkbox(checkbox: &FormCheckBox) -> SdtCheckbox {
    SdtCheckbox {
        checked: checkbox.checked.or(checkbox.default).unwrap_or(false),
        checked_state: None,
        unchecked_state: None,
    }
}

fn checkbox_glyph(symbol: &SdtCheckboxSymbol) -> Option<char> {
    char::from_u32(u32::from_str_radix(symbol.val.trim(), 16).ok()?)
}

fn rewrite_checkbox_content(inlines: &mut Vec<InlineNode>, glyph: char, font: Option<&str>) {
    const PRIVATE_USE_BASE: u32 = 0xF000;

    let existing = inlines.iter().find_map(|inline| match inline {
        InlineNode::Symbol(symbol) => Some((
            symbol.id,
            symbol.properties.get().clone(),
            symbol.font.clone(),
            symbol.char >= PRIVATE_USE_BASE,
        )),
        InlineNode::Run(run) => Some((
            run.id,
            run.properties.get().clone(),
            font.unwrap_or_default().to_owned(),
            false,
        )),
        _ => None,
    });
    let Some((id, properties, existing_font, in_private_use)) = existing else {
        return;
    };
    let face = font.filter(|f| !f.is_empty()).unwrap_or(&existing_font);
    if face.is_empty() {
        return;
    }
    let code = u32::from(glyph);
    let code = if in_private_use && code < 0x100 {
        PRIVATE_USE_BASE + code
    } else {
        code
    };
    inlines.clear();
    inlines.push(InlineNode::Symbol(Box::new(Symbol {
        id,
        font: face.to_owned(),
        char: code,
        properties: properties.into(),
    })));
}

fn collect_block_text_all_surfaces(document: &Document, out: &mut Vec<(NodeId, String)>) {
    for blocks in surface_block_lists(document) {
        collect_block_text(blocks, out);
    }
}

type ObjectNodesByParagraph = HashMap<NodeId, ParagraphObjectNodes>;

#[cfg(test)]
thread_local! {
    static CARRIER_VISITS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

#[cfg(test)]
fn note_carrier_visit() {
    CARRIER_VISITS.with(|visits| visits.set(visits.get() + 1));
}

#[cfg(not(test))]
#[inline(always)]
fn note_carrier_visit() {}

#[derive(Default)]
struct ObjectIndex {
    floating: std::collections::HashSet<NodeId>,
    groups: HashMap<NodeId, GroupObjectRef>,
    frames: HashMap<NodeId, ObjectFrame>,
}

impl ObjectIndex {
    fn build(document: &Document) -> Self {
        let mut index = Self::default();
        for blocks in surface_block_lists(document) {
            visit_anchors_in_blocks(blocks, &mut |id, anchor| {
                note_carrier_visit();
                if anchor.is_some() {
                    index.floating.insert(id);
                }
                false
            });
        }
        visit_group_refs_in_blocks(document.body(), &mut |id, reference| {
            note_carrier_visit();
            index.groups.entry(id).or_insert_with(reference);
            false
        });
        visit_frames_in_blocks(document.body(), &mut |id, frame| {
            note_carrier_visit();
            index.frames.entry(id).or_insert(frame);
            false
        });
        index
    }

    fn frame(&self, node: NodeId) -> ObjectFrame {
        self.frames.get(&node).copied().unwrap_or_default()
    }
}

#[derive(Debug, Default)]
struct ParagraphObjectNodes {
    images: Vec<InlineImageNode>,
    text_boxes: Vec<NodeId>,
    charts: Vec<NodeId>,
    wrapped: Vec<NodeId>,
}

#[derive(Debug)]
struct ClaimedObjectNodes {
    images: Vec<bool>,
    text_boxes: Vec<bool>,
    charts: Vec<bool>,
}

#[derive(Clone, Debug)]
struct InlineImageNode {
    node: NodeId,
    media: Option<String>,
    embedded_kind: Option<&'static str>,
}

#[cfg(test)]
use crate::docs::command::charts::default_chart_projection;
use crate::docs::command::charts::{
    chart_colors_by_point, chart_group_for_kind, unpainted_chart_refusal,
};
use crate::docs::command::objects::visit_anchors_in_blocks;

fn chart_objects_in_blocks(blocks: &[BlockNode], out: &mut Vec<NodeId>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => chart_objects_in_inlines(&paragraph.inlines, out),
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        chart_objects_in_blocks(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => chart_objects_in_blocks(&sdt.blocks, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn chart_objects_in_inlines(inlines: &[InlineNode], out: &mut Vec<NodeId>) {
    for inline in inlines {
        if let InlineNode::EmbeddedObject(object) = inline
            && object.kind == EmbeddedKind::Chart
        {
            out.push(object.id);
        }
        match inline_descent(inline) {
            InlineDescent::Inlines(nested) => chart_objects_in_inlines(nested, out),
            InlineDescent::Blocks(blocks) => chart_objects_in_blocks(blocks, out),
            InlineDescent::Group(children) => {
                group_block_stories(children, &mut |blocks| {
                    chart_objects_in_blocks(blocks, out);
                });
            }
            InlineDescent::Leaf => {}
        }
    }
}

fn chart_objects_under_in_blocks(
    blocks: &[BlockNode],
    object: NodeId,
    out: &mut Vec<NodeId>,
) -> bool {
    for block in blocks {
        let found = match block {
            BlockNode::Paragraph(paragraph) => {
                chart_objects_under_in_inlines(&paragraph.inlines, object, out)
            }
            BlockNode::Table(table) => table.rows.iter().any(|row| {
                row.cells
                    .iter()
                    .any(|cell| chart_objects_under_in_blocks(&cell.blocks, object, out))
            }),
            BlockNode::Sdt(sdt) => chart_objects_under_in_blocks(&sdt.blocks, object, out),
            BlockNode::AltChunk(_) => false,
        };
        if found {
            return true;
        }
    }
    false
}

fn chart_objects_under_in_inlines(
    inlines: &[InlineNode],
    object: NodeId,
    out: &mut Vec<NodeId>,
) -> bool {
    for inline in inlines {
        if inline.id() == object {
            chart_objects_in_inlines(core::slice::from_ref(inline), out);
            return true;
        }
        let found = match inline_descent(inline) {
            InlineDescent::Inlines(nested) => chart_objects_under_in_inlines(nested, object, out),
            InlineDescent::Blocks(blocks) => chart_objects_under_in_blocks(blocks, object, out),
            InlineDescent::Group(children) => {
                let mut found = false;
                group_block_stories(children, &mut |blocks| {
                    found = found || chart_objects_under_in_blocks(blocks, object, out);
                });
                found
            }
            InlineDescent::Leaf => false,
        };
        if found {
            return true;
        }
    }
    false
}

const fn embedded_object_kind(kind: &EmbeddedKind) -> &'static str {
    match kind {
        EmbeddedKind::Chart => "chart",
        EmbeddedKind::Diagram => "diagram",
        EmbeddedKind::OleObject | EmbeddedKind::Other(_) => "embedded",
    }
}

fn drawing_hyperlink_of(document: &Document, node: NodeId) -> Option<DrawingHyperlink> {
    drawing_hyperlink_with_paragraph(document, node).map(|(link, _)| link)
}

fn drawing_hyperlink_with_paragraph(
    document: &Document,
    node: NodeId,
) -> Option<(DrawingHyperlink, NodeId)> {
    fn in_group(children: &[GroupChild], node: NodeId) -> Option<DrawingHyperlink> {
        for child in children {
            let found = match child {
                GroupChild::Picture(picture) if picture.id == node => picture.hyperlink.clone(),
                GroupChild::Shape(shape) if shape.id == node => shape.hyperlink.clone(),
                GroupChild::TextBox(text_box) if text_box.id == node => text_box.hyperlink.clone(),
                GroupChild::Group(group) if group.id == node => group.hyperlink.clone(),
                GroupChild::Group(group) => in_group(&group.children, node),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    fn in_inlines(inlines: &[InlineNode], node: NodeId) -> Option<DrawingHyperlink> {
        for inline in inlines {
            let found = match inline {
                InlineNode::Drawing(drawing) if drawing.id == node => drawing.hyperlink.clone(),
                InlineNode::AnchoredDrawing(drawing) if drawing.id == node => {
                    drawing.hyperlink.clone()
                }
                InlineNode::Group(group) if group.id == node => group.hyperlink.clone(),
                InlineNode::Group(group) => in_group(&group.children, node),
                InlineNode::TextBox(text_box) if text_box.id == node => text_box.hyperlink.clone(),
                InlineNode::Hyperlink(link) => in_inlines(&link.inlines, node),
                InlineNode::Sdt(sdt) => in_inlines(&sdt.inlines, node),
                InlineNode::Field(field) => in_inlines(&field.inlines, node),
                InlineNode::Revision(revision) => in_inlines(&revision.inlines, node),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    let mut found = None;
    visit_paragraphs_all_surfaces(document, &mut |paragraph| {
        if found.is_none() {
            found = in_inlines(&paragraph.inlines, node).map(|link| (link, paragraph.id));
        }
    });
    found
}

fn innermost_cell_containing(
    blocks: &[BlockNode],
    node: NodeId,
) -> Option<&crate::docs::model::v1::TableCell> {
    for block in blocks {
        match block {
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(inner) = innermost_cell_containing(&cell.blocks, node) {
                            return Some(inner);
                        }
                        let mut paragraphs = Vec::new();
                        collect_cell_flow_text(&cell.blocks, &mut paragraphs);
                        if paragraphs.iter().any(|(id, _)| *id == node) {
                            return Some(cell);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(cell) = innermost_cell_containing(&sdt.blocks, node) {
                    return Some(cell);
                }
            }
            BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn collect_cell_flow_text(blocks: &[BlockNode], out: &mut Vec<(NodeId, u32)>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => out.push((
                paragraph.id,
                node_plain_text(&paragraph.inlines).len() as u32,
            )),
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_cell_flow_text(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_cell_flow_text(&sdt.blocks, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn blocks_contain_text_box_story(blocks: &[BlockNode]) -> bool {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let mut text_box_paragraphs = Vec::new();
                collect_text_box_text(&paragraph.inlines, &mut text_box_paragraphs);
                if !text_box_paragraphs.is_empty() {
                    return true;
                }
            }
            BlockNode::Table(table) => {
                if table.rows.iter().any(|row| {
                    row.cells
                        .iter()
                        .any(|cell| blocks_contain_text_box_story(&cell.blocks))
                }) {
                    return true;
                }
            }
            BlockNode::Sdt(sdt) => {
                if blocks_contain_text_box_story(&sdt.blocks) {
                    return true;
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    false
}

#[derive(Clone, Debug, serde::Serialize)]
struct ChecklistMarkerJson {
    node: String,
    page: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    checked: bool,
}

fn collect_checklist_paragraphs_all(
    document: &Document,
    doc: &WasmDocument,
    out: &mut Vec<(NodeId, bool)>,
) {
    for blocks in surface_block_lists(document) {
        collect_checklist_paragraphs(blocks, doc, out);
    }
}

fn collect_checklist_paragraphs(
    blocks: &[BlockNode],
    doc: &WasmDocument,
    out: &mut Vec<(NodeId, bool)>,
) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(p) => {
                if let Some(checked) = p
                    .properties
                    .numbering
                    .and_then(|n| doc.checklist_state_of_instance(n.instance))
                {
                    out.push((p.id, checked));
                }
            }
            BlockNode::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        collect_checklist_paragraphs(&cell.blocks, doc, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_checklist_paragraphs(&sdt.blocks, doc, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

const MAX_A11Y_NESTING: u32 = 16;

fn is_private_use(c: char) -> bool {
    matches!(u32::from(c), 0xE000..=0xF8FF | 0xF_0000..=0xF_FFFD | 0x10_0000..=0x10_FFFD)
}

fn a11y_plain_text(inlines: &[InlineNode]) -> String {
    let mut out = String::new();
    append_a11y_text(inlines, &mut out);
    out
}

fn math_a11y_text(math: &crate::docs::model::v1::Math) -> String {
    if math.text.is_empty() {
        "[equation]".to_owned()
    } else {
        format!("[{}]", math.text)
    }
}

fn note_reference_a11y_text(
    notes: &NoteAnchorLengths,
    reference: &crate::docs::model::v1::NoteReference,
) -> String {
    let kind = match reference.kind {
        NoteKind::Footnote => "footnote",
        NoteKind::Endnote => "endnote",
    };
    format!("[{kind} {}]", notes.label_of(reference))
}

fn append_a11y_text(inlines: &[InlineNode], out: &mut String) {
    for inline in inlines {
        match inline {
            InlineNode::Sdt(sdt) if sdt_form_checkbox(sdt).is_some() => {}
            InlineNode::Sdt(sdt) => append_a11y_text(&sdt.inlines, out),
            InlineNode::Hyperlink(hyperlink) => append_a11y_text(&hyperlink.inlines, out),
            InlineNode::Revision(revision)
                if revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup) =>
            {
                append_a11y_text(&revision.inlines, out);
            }
            InlineNode::Revision(_) => {}
            leaf => out.extend(
                node_plain_text(core::slice::from_ref(leaf))
                    .chars()
                    .filter(|c| !is_private_use(*c)),
            ),
        }
    }
}

fn sdt_form_checkbox(sdt: &crate::docs::model::v1::InlineSdt) -> Option<&SdtCheckbox> {
    match sdt.properties.data.as_ref() {
        Some(SdtControlData::Checkbox(checkbox)) => Some(checkbox),
        _ => None,
    }
}

fn a11y_checkbox(
    sdt: &crate::docs::model::v1::InlineSdt,
    checkbox: &SdtCheckbox,
) -> A11yCheckboxJson {
    let declared = sdt
        .properties
        .alias
        .as_ref()
        .or(sdt.properties.tag.as_ref())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    A11yCheckboxJson {
        node: sdt.id.to_string(),
        checked: checkbox.checked,
        name: declared,
    }
}

fn apply_visible_label(checkbox: &mut A11yCheckboxJson, label: &str) {
    let label = label.trim();
    if !label.is_empty() {
        checkbox.name = Some(label.to_owned());
    }
}

fn count_a11y_checkboxes(inlines: &[InlineNode]) -> usize {
    inlines
        .iter()
        .map(|inline| match inline {
            InlineNode::Sdt(sdt) if sdt_form_checkbox(sdt).is_some() => 1,
            InlineNode::Sdt(sdt) => count_a11y_checkboxes(&sdt.inlines),
            InlineNode::Hyperlink(hyperlink) => count_a11y_checkboxes(&hyperlink.inlines),
            InlineNode::Field(field) => count_a11y_checkboxes(&field.inlines),
            InlineNode::Revision(revision)
                if revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup) =>
            {
                count_a11y_checkboxes(&revision.inlines)
            }
            _ => 0,
        })
        .sum()
}

fn collect_cell_checkboxes(
    blocks: &[BlockNode],
    into_tables: bool,
    out: &mut Vec<A11yCheckboxJson>,
) {
    fn from_inlines(inlines: &[InlineNode], out: &mut Vec<A11yCheckboxJson>) {
        for inline in inlines {
            match inline {
                InlineNode::Sdt(sdt) => {
                    if let Some(checkbox) = sdt_form_checkbox(sdt) {
                        out.push(a11y_checkbox(sdt, checkbox));
                    } else {
                        from_inlines(&sdt.inlines, out);
                    }
                }
                InlineNode::Hyperlink(hyperlink) => from_inlines(&hyperlink.inlines, out),
                InlineNode::Field(field) => from_inlines(&field.inlines, out),
                InlineNode::Revision(revision)
                    if revision
                        .kind
                        .contributes_to(ReviewProjection::FinalWithMarkup) =>
                {
                    from_inlines(&revision.inlines, out);
                }
                _ => {}
            }
        }
    }
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => from_inlines(&paragraph.inlines, out),
            BlockNode::Table(table) => {
                if into_tables {
                    for row in &table.rows {
                        for cell in &row.cells {
                            collect_cell_checkboxes(&cell.blocks, true, out);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_cell_checkboxes(&sdt.blocks, into_tables, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn a11y_cell_text(blocks: &[BlockNode], out: &mut Vec<String>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let text = a11y_plain_text(&paragraph.inlines);
                if !text.trim().is_empty() {
                    out.push(text);
                }
                collect_text_box_a11y_text(&paragraph.inlines, out);
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        a11y_cell_text(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => a11y_cell_text(&sdt.blocks, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn collect_text_box_a11y_text(inlines: &[InlineNode], out: &mut Vec<String>) {
    fn from_group(children: &[GroupChild], out: &mut Vec<String>) {
        for child in children {
            match child {
                GroupChild::TextBox(text_box) => a11y_cell_text(&text_box.blocks, out),
                GroupChild::Group(group) => from_group(&group.children, out),
                GroupChild::Picture(_) | GroupChild::Shape(_) => {}
            }
        }
    }
    for inline in inlines {
        match inline {
            InlineNode::TextBox(text_box) => a11y_cell_text(&text_box.blocks, out),
            InlineNode::Group(group) => from_group(&group.children, out),
            InlineNode::Hyperlink(hyperlink) => collect_text_box_a11y_text(&hyperlink.inlines, out),
            InlineNode::Field(field) => collect_text_box_a11y_text(&field.inlines, out),
            InlineNode::Sdt(sdt) => collect_text_box_a11y_text(&sdt.inlines, out),
            _ => {}
        }
    }
}

fn a11y_row_cells(row: &crate::docs::model::v1::TableRow, depth: u32) -> Vec<A11yCellJson> {
    let mut cells: Vec<A11yCellJson> = row
        .cells
        .iter()
        .map(|cell| {
            let mut parts = Vec::new();
            a11y_cell_text(&cell.blocks, &mut parts);
            let text = join_a11y_parts(&parts);
            let nested = depth < MAX_A11Y_NESTING && cell_holds_table(&cell.blocks);
            let mut blocks = Vec::new();
            if nested {
                a11y_cell_blocks(&cell.blocks, depth, &mut blocks);
            }
            let mut checkboxes = Vec::new();
            collect_cell_checkboxes(&cell.blocks, !nested, &mut checkboxes);
            if checkboxes.len() == 1 {
                let own = if nested {
                    blocks
                        .iter()
                        .filter_map(|block| match block {
                            A11yBlockJson::Paragraph { text } => Some(text.as_str()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    text.clone()
                };
                apply_visible_label(&mut checkboxes[0], &own);
            }
            A11yCellJson {
                text,
                checkboxes,
                blocks,
                col_span: 1,
                row_span: 1,
                grid_column: 0,
            }
        })
        .collect();
    let texts = cells
        .iter()
        .map(|cell| cell.text.clone())
        .collect::<Vec<_>>();
    for index in 0..cells.len() {
        if cells[index].checkboxes.len() != 1 || !cells[index].text.trim().is_empty() {
            continue;
        }
        let right = texts[index + 1..]
            .iter()
            .find(|text| !text.trim().is_empty());
        let left = texts[..index]
            .iter()
            .rev()
            .find(|text| !text.trim().is_empty());
        if let Some(label) = right.or(left) {
            let label = label.clone();
            apply_visible_label(&mut cells[index].checkboxes[0], &label);
        }
    }
    cells
}

fn a11y_header_rows(table: &Table) -> Vec<u32> {
    table
        .rows
        .iter()
        .enumerate()
        .filter(|(index, row)| {
            row.properties.header
                || row
                    .properties
                    .conditional_format
                    .is_some_and(|cnf| cnf.first_row)
                || (*index == 0 && table.properties.look.first_row)
        })
        .map(|(index, _)| u32::try_from(index).unwrap_or(u32::MAX))
        .collect()
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum A11yBlockJson {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        text: String,
    },
    ListItem {
        ordered: bool,
        level: u8,
        text: String,
    },
    Image {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        alt: Option<String>,
    },
    Checkbox(A11yCheckboxJson),
    #[serde(rename_all = "camelCase")]
    Table {
        rows: Vec<Vec<A11yCellJson>>,
        #[serde(default)]
        header_rows: Vec<u32>,
        #[serde(default)]
        row_header_column: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct A11yCellJson {
    #[serde(default)]
    text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    checkboxes: Vec<A11yCheckboxJson>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blocks: Vec<A11yBlockJson>,
    #[serde(default = "one_span", skip_serializing_if = "is_one_span")]
    col_span: u32,
    #[serde(default = "one_span", skip_serializing_if = "is_one_span")]
    row_span: u32,
    #[serde(default)]
    grid_column: u32,
}

const fn one_span() -> u32 {
    1
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_one_span(span: &u32) -> bool {
    *span == 1
}

fn a11y_table_rows(table: &Table, depth: u32) -> Vec<Vec<A11yCellJson>> {
    let grid = TableGridMap::build(table);
    table
        .rows
        .iter()
        .enumerate()
        .map(|(r, row)| {
            a11y_row_cells(row, depth)
                .into_iter()
                .zip(grid.row(r))
                .filter(|(_, slot)| !slot.continuation)
                .map(|(mut cell, slot)| {
                    let region = grid.region(slot.region);
                    cell.col_span = region.column_count() as u32;
                    cell.row_span = region.row_count() as u32;
                    cell.grid_column = slot.first_column as u32;
                    cell
                })
                .collect()
        })
        .collect()
}

fn a11y_table_block(table: &Table, depth: u32) -> A11yBlockJson {
    A11yBlockJson::Table {
        rows: a11y_table_rows(table, depth),
        header_rows: a11y_header_rows(table),
        row_header_column: table.properties.look.first_column,
        caption: table.properties.caption.clone(),
        description: table.properties.description.clone(),
    }
}

fn cell_holds_table(blocks: &[BlockNode]) -> bool {
    blocks.iter().any(|block| match block {
        BlockNode::Table(_) => true,
        BlockNode::Sdt(sdt) => cell_holds_table(&sdt.blocks),
        BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => false,
    })
}

fn a11y_cell_blocks(blocks: &[BlockNode], depth: u32, out: &mut Vec<A11yBlockJson>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(_) => {
                let mut parts = Vec::new();
                a11y_cell_text(std::slice::from_ref(block), &mut parts);
                let text = join_a11y_parts(&parts);
                if !text.is_empty() {
                    out.push(A11yBlockJson::Paragraph { text });
                }
            }
            BlockNode::Table(table) => out.push(a11y_table_block(table, depth + 1)),
            BlockNode::Sdt(sdt) => a11y_cell_blocks(&sdt.blocks, depth, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn join_a11y_parts(parts: &[String]) -> String {
    parts
        .iter()
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct A11yCheckboxJson {
    node: String,
    checked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ObjectOrderEntryJson {
    node: String,
    surface: String,
    root: String,
    subject: String,
    path: Vec<u32>,
    kind: String,
    page: u32,
    anchored: bool,
    can_resize: bool,
    can_rotate: bool,
    can_move: bool,
    can_move_in_text: bool,
    can_wrap: bool,
    can_delete: bool,
    can_alt_text: bool,
    can_crop: bool,
    can_fill: bool,
    can_stroke: bool,
    can_edit_text: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    capability_reasons: BTreeMap<String, String>,
    locks_aspect_ratio: bool,
}

fn find_text_match(
    nodes: &[(NodeId, String)],
    query: &str,
    start_idx: usize,
    start_offset: usize,
    forward: bool,
    match_case: bool,
) -> Option<TextMatch> {
    if forward {
        if let Some(hit) = find_in_node_after(
            nodes[start_idx].0,
            &nodes[start_idx].1,
            query,
            start_offset,
            match_case,
        ) {
            return Some(hit);
        }
        for (node, text) in nodes.iter().skip(start_idx + 1) {
            if let Some(hit) = find_in_node_after(*node, text, query, 0, match_case) {
                return Some(hit);
            }
        }
        for (node, text) in nodes.iter().take(start_idx) {
            if let Some(hit) = find_in_node_after(*node, text, query, 0, match_case) {
                return Some(hit);
            }
        }
        find_in_node_before(
            nodes[start_idx].0,
            &nodes[start_idx].1,
            query,
            start_offset,
            match_case,
        )
    } else {
        if let Some(hit) = find_in_node_before(
            nodes[start_idx].0,
            &nodes[start_idx].1,
            query,
            start_offset,
            match_case,
        ) {
            return Some(hit);
        }
        for (node, text) in nodes[..start_idx].iter().rev() {
            if let Some(hit) = find_in_node_before(*node, text, query, text.len(), match_case) {
                return Some(hit);
            }
        }
        for (node, text) in nodes.iter().skip(start_idx + 1).rev() {
            if let Some(hit) = find_in_node_before(*node, text, query, text.len(), match_case) {
                return Some(hit);
            }
        }
        find_in_node_after(
            nodes[start_idx].0,
            &nodes[start_idx].1,
            query,
            start_offset,
            match_case,
        )
    }
}

fn find_in_node_after(
    node: NodeId,
    text: &str,
    query: &str,
    min_offset: usize,
    match_case: bool,
) -> Option<TextMatch> {
    find_spans(text, query, match_case)
        .into_iter()
        .find(|(start, _)| *start >= min_offset)
        .map(|(start, end)| TextMatch::new(node, start, end))
}

fn find_in_node_before(
    node: NodeId,
    text: &str,
    query: &str,
    max_offset: usize,
    match_case: bool,
) -> Option<TextMatch> {
    find_spans(text, query, match_case)
        .into_iter()
        .take_while(|(_, end)| *end <= max_offset)
        .last()
        .map(|(start, end)| TextMatch::new(node, start, end))
}

fn find_spans(text: &str, query: &str, match_case: bool) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let qchars = query.chars().count();
    if qchars == 0 {
        return Vec::new();
    }
    let query_folded = if match_case {
        String::new()
    } else {
        query.to_lowercase()
    };
    let mut offsets: Vec<usize> = text.char_indices().map(|(idx, _)| idx).collect();
    offsets.push(text.len());
    if offsets.len() <= qchars {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..=(offsets.len() - qchars - 1) {
        let start = offsets[i];
        let end = offsets[i + qchars];
        let candidate = &text[start..end];
        let matched = if match_case {
            candidate == query
        } else {
            candidate.to_lowercase() == query_folded
        };
        if matched {
            out.push((start, end));
        }
    }
    out
}

fn parse_pos(node: &str, offset: u32) -> Option<ModelPos> {
    Some(ModelPos::new(NodeId::from_str(node).ok()?, offset))
}

#[cfg(test)]
fn parse_common_field(kind: &str, result: String) -> Result<CommonField, String> {
    crate::docs::command::fields::common_field(kind, result)
}

fn parse_range(
    start_node: &str,
    start_offset: u32,
    end_node: &str,
    end_offset: u32,
) -> Option<ModelRange> {
    Some(ModelRange::new(
        parse_pos(start_node, start_offset)?,
        parse_pos(end_node, end_offset)?,
    ))
}

fn effective_run_properties_in_range(
    document: &Document,
    node: NodeId,
    start: u32,
    end: u32,
) -> Vec<RunProperties> {
    let Some(paragraph) = find_paragraph_any(document, node) else {
        return Vec::new();
    };
    let cascade = StyleCascade::new(document.definitions());
    let paragraph_style = cascade.paragraph_style(&paragraph.properties);
    run_properties_in_range(
        document,
        EditRange {
            start: Pos::new(node, start),
            end: Pos::new(node, end),
        },
    )
    .into_iter()
    .map(|direct| cascade.resolve_run(paragraph_style, direct))
    .collect()
}

fn shared_language_in_range(document: &Document, node: NodeId, start: u32, end: u32) -> String {
    let properties = effective_run_properties_in_range(document, node, start, end);
    let mut shared: Option<&str> = None;
    for run in &properties {
        let value = run
            .language
            .as_ref()
            .and_then(|language| language.value.as_deref())
            .unwrap_or_default();
        if value.is_empty() {
            return String::new();
        }
        match shared {
            None => shared = Some(value),
            Some(existing) if existing == value => {}
            Some(_) => return String::new(),
        }
    }
    shared.unwrap_or_default().to_string()
}

thread_local! {
    static PROOF_FINGER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    #[cfg(test)]
    static PROOF_BLOCKS_EXAMINED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    #[cfg(test)]
    static PARAGRAPHS_COUNTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn shared_language_of_paragraph(
    cascade: &StyleCascade<'_>,
    paragraph: &Paragraph,
    start: u32,
    end: u32,
) -> String {
    let paragraph_style = cascade.paragraph_style(&paragraph.properties);
    let mut shared: Option<String> = None;
    for direct in crate::docs::edit::run_properties_in_paragraph_range(paragraph, start, end) {
        let run = cascade.resolve_run(paragraph_style, direct);
        let value = run
            .language
            .as_ref()
            .and_then(|language| language.value.as_deref())
            .unwrap_or_default();
        if value.is_empty() {
            return String::new();
        }
        match &shared {
            None => shared = Some(value.to_owned()),
            Some(existing) if existing == value => {}
            Some(_) => return String::new(),
        }
    }
    shared.unwrap_or_default()
}

fn effective_caret_run_properties(
    document: &Document,
    node: NodeId,
    offset: u32,
) -> Option<RunProperties> {
    let paragraph = find_paragraph_any(document, node)?;
    let cascade = StyleCascade::new(document.definitions());
    let direct = caret_run_properties(document, node, offset)
        .cloned()
        .unwrap_or_default();
    Some(cascade.resolve_run(cascade.paragraph_style(&paragraph.properties), &direct))
}

fn format_from_effective_runs(properties: &[RunProperties]) -> Format {
    if properties.is_empty() {
        return Format::default();
    }
    let state = |f: fn(&RunProperties) -> Option<bool>| {
        let first = f(&properties[0]) == Some(true);
        if properties
            .iter()
            .skip(1)
            .all(|properties| (f(properties) == Some(true)) == first)
        {
            u8::from(first)
        } else {
            2
        }
    };
    Format {
        bold_state: state(|properties| properties.bold),
        italic_state: state(|properties| properties.italic),
        underline_state: state(|properties| properties.underline),
        strike_state: state(|properties| properties.strike),
    }
}

fn run_style_from_effective_runs(document: &Document, properties: &[RunProperties]) -> RunStyle {
    if properties.is_empty() {
        return RunStyle::default();
    }
    let scheme = document.definitions().font_scheme.as_ref();
    let size = uniform_value(properties, |p| p.size_half_points);
    let color = uniform_value(properties, |p| p.color);
    let font = uniform_value(properties, |p| {
        requested_font_family(p, scheme)
            .unwrap_or_else(|| crate::docs::layout::fonts::ROBOTO_FAMILY_NAME.to_owned())
    });
    let highlight = uniform_value(properties, |p| p.highlight);
    let underline_style = uniform_value(properties, |p| p.underline_style.unwrap_or_default());
    let underline_color = uniform_value(properties, |p| p.underline_color);
    let vertical_alignment = uniform_value(properties, |p| {
        p.vertical_alignment.unwrap_or(VerticalAlignment::Baseline)
    });
    let size_mixed = size.is_none();
    let color_mixed = color.is_none();
    let font_mixed = font.is_none();
    let highlight_mixed = highlight.is_none();
    let underline_style_mixed = underline_style.is_none();
    let underline_color_mixed = underline_color.is_none();
    let vertical_align_mixed = vertical_alignment.is_none();
    let vertical_align = vertical_alignment.map_or_else(String::new, |alignment| match alignment {
        VerticalAlignment::Superscript => "super".to_owned(),
        VerticalAlignment::Subscript => "sub".to_owned(),
        VerticalAlignment::Baseline => "baseline".to_owned(),
    });
    RunStyle {
        size_points: size
            .flatten()
            .map_or(0.0, |half_points| half_points as f32 / 2.0),
        size_mixed,
        color: color
            .flatten()
            .map_or_else(String::new, |color| match color {
                Color::Rgb(c) => format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b),
                Color::Auto | Color::Theme(_) => String::new(),
            }),
        color_mixed,
        font: font.unwrap_or_default(),
        font_mixed,
        highlight: highlight.map_or_else(String::new, |value| {
            value.map_or_else(|| "none".to_owned(), highlight_name)
        }),
        highlight_mixed,
        underline_style: underline_style.map_or_else(String::new, underline_style_name),
        underline_style_mixed,
        underline_color: underline_color.flatten().map_or_else(String::new, |c| {
            format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
        }),
        underline_color_mixed,
        superscript: vertical_align == "super",
        subscript: vertical_align == "sub",
        vertical_align,
        vertical_align_mixed,
    }
}

fn uniform_value<T: Clone + PartialEq>(
    properties: &[RunProperties],
    value: impl Fn(&RunProperties) -> T,
) -> Option<T> {
    let first = value(&properties[0]);
    properties
        .iter()
        .skip(1)
        .all(|properties| value(properties) == first)
        .then_some(first)
}

fn uniform_slice<T: Clone + PartialEq>(values: &[T]) -> Option<T> {
    let first = values.first()?.clone();
    values
        .iter()
        .skip(1)
        .all(|value| value == &first)
        .then_some(first)
}

fn toggle_paragraph_flag(field: &mut Option<bool>, on: bool) {
    *field = match (on, *field) {
        (true, _) => Some(true),
        (false, Some(true)) => None,
        (false, _) => Some(false),
    };
}

fn bool_selection_state(
    properties: &[ParagraphProperties],
    value: impl Fn(&ParagraphProperties) -> bool,
) -> u8 {
    let first = value(&properties[0]);
    if properties
        .iter()
        .skip(1)
        .all(|properties| value(properties) == first)
    {
        u8::from(first)
    } else {
        2
    }
}

fn alignment_name(alignment: Alignment) -> &'static str {
    match alignment {
        Alignment::Start => "start",
        Alignment::Center => "center",
        Alignment::End => "end",
        Alignment::Justify => "justify",
    }
}

fn paragraph_border_style_token(style: &str) -> Result<&'static str, String> {
    match style {
        "nil" | "none" => Ok("none"),
        _ => border_style_token(style).ok_or_else(|| {
            crate::docs::edit::refusal::marked(
                "paragraph.border-style-unknown",
                &format!("{style} is not a supported paragraph border line style."),
            )
        }),
    }
}

fn apply_advanced_border(p: &mut ParagraphProperties, edges: &str, edge: &BorderEdge) {
    let value = Some(edge.clone());
    match edges {
        "none" => {
            let off = Some(BorderEdge {
                style: "none".into(),
                size_eighth_points: None,
                color: None,
                space_points: None,
                theme_color: None,
            });
            p.borders.top = off.clone();
            p.borders.bottom = off.clone();
            p.borders.start = off.clone();
            p.borders.end = off.clone();
            p.borders.between = off.clone();
            p.borders.bar = off;
        }
        "box" => {
            p.borders.top = value.clone();
            p.borders.bottom = value.clone();
            p.borders.start = value.clone();
            p.borders.end = value;
        }
        "top" => p.borders.top = value,
        "bottom" => p.borders.bottom = value,
        "left" => p.borders.start = value,
        "right" => p.borders.end = value,
        "between" => p.borders.between = value,
        _ => {}
    }
}

fn reset_paragraph_presentation(p: &mut ParagraphProperties) {
    *p = ParagraphProperties {
        style_ref: p.style_ref,
        numbering: p.numbering,
        numbering_none: p.numbering_none,
        section_break: p.section_break,
        mark_revision: p.mark_revision.clone(),
        prop_change: p.prop_change.clone(),
        ..Default::default()
    };
}

fn tab_leader_from_code(code: u8) -> Option<crate::docs::model::v1::TabLeader> {
    use crate::docs::model::v1::TabLeader;
    match code {
        1 => Some(TabLeader::Dot),
        2 => Some(TabLeader::Hyphen),
        3 => Some(TabLeader::Underscore),
        4 => Some(TabLeader::MiddleDot),
        5 => Some(TabLeader::Heavy),
        _ => None,
    }
}

fn tab_leader_code(leader: Option<crate::docs::model::v1::TabLeader>) -> i32 {
    use crate::docs::model::v1::TabLeader;
    match leader {
        None => 0,
        Some(TabLeader::Dot) => 1,
        Some(TabLeader::Hyphen) => 2,
        Some(TabLeader::Underscore) => 3,
        Some(TabLeader::MiddleDot) => 4,
        Some(TabLeader::Heavy) => 5,
    }
}

fn paragraph_border_mask(borders: &ParagraphBorders) -> u8 {
    u8::from(borders.top.is_some())
        | (u8::from(borders.bottom.is_some()) << 1)
        | (u8::from(borders.start.is_some()) << 2)
        | (u8::from(borders.end.is_some()) << 3)
}

fn pack_rgb(color: RgbColor) -> u32 {
    (u32::from(color.r) << 16) | (u32::from(color.g) << 8) | u32::from(color.b)
}

fn flat_rect(page: u32, rect: Rect) -> [i32; 5] {
    [
        page as i32,
        rect.origin.x.raw(),
        rect.origin.y.raw(),
        rect.size.width.raw(),
        rect.size.height.raw(),
    ]
}

fn object_locks_aspect_ratio(
    object: &ObjectBox,
    definitions: &crate::docs::model::v1::Definitions,
    top_level: bool,
) -> bool {
    definitions.locks_aspect_ratio(object.root)
        || (top_level
            && object.subject != object.root
            && definitions.locks_aspect_ratio(object.subject))
}

fn object_hit_payload(
    object: ObjectBox,
    definitions: &crate::docs::model::v1::Definitions,
    top_level: bool,
) -> ObjectHitPayload {
    ObjectHitPayload {
        locks_aspect_ratio: object_locks_aspect_ratio(&object, definitions, top_level),
        root: object.root.to_string(),
        subject: object.subject.to_string(),
        path: object.path,
        kind: object.kind,
        page: object.page,
        rect: flat_rect(object.page, object.rect),
        anchored: object.anchored,
        capabilities: object.capabilities,
    }
}

fn object_order_entry(
    object: ObjectBox,
    definitions: &crate::docs::model::v1::Definitions,
    top_level: bool,
) -> ObjectOrderEntryJson {
    let capability_reasons = capability_refusals(object.kind, object.anchored, object.capabilities)
        .into_iter()
        .map(|(name, reason)| (name.to_owned(), reason.to_owned()))
        .collect();
    ObjectOrderEntryJson {
        capability_reasons,
        locks_aspect_ratio: object_locks_aspect_ratio(&object, definitions, top_level),
        node: object.subject.to_string(),
        surface: "body".to_owned(),
        root: object.root.to_string(),
        subject: object.subject.to_string(),
        path: object.path,
        kind: object.kind.to_owned(),
        page: object.page,
        anchored: object.anchored,
        can_resize: object.capabilities.can_resize,
        can_rotate: object.capabilities.can_rotate,
        can_move: object.capabilities.can_move,
        can_move_in_text: object.capabilities.can_move_in_text,
        can_wrap: object.capabilities.can_wrap,
        can_delete: object.capabilities.can_delete,
        can_alt_text: object.capabilities.can_alt_text,
        can_crop: object.capabilities.can_crop,
        can_fill: object.capabilities.can_fill,
        can_stroke: object.capabilities.can_stroke,
        can_edit_text: object.capabilities.can_edit_text,
    }
}

fn union_rect(a: Rect, b: Rect) -> Rect {
    let left = a.origin.x.raw().min(b.origin.x.raw());
    let top = a.origin.y.raw().min(b.origin.y.raw());
    let right = a.right().raw().max(b.right().raw());
    let bottom = a.bottom().raw().max(b.bottom().raw());
    Rect::new(
        Point::new(Twip(left), Twip(top)),
        Size::new(Twip(right - left), Twip(bottom - top)),
    )
}

fn block_node_id(block: &BlockNode) -> NodeId {
    match block {
        BlockNode::Paragraph(paragraph) => paragraph.id,
        BlockNode::Table(table) => table.id,
        BlockNode::Sdt(sdt) => sdt.id,
        BlockNode::AltChunk(chunk) => chunk.id,
    }
}

fn block_holds(block: &BlockNode, node: NodeId) -> bool {
    match block {
        BlockNode::Paragraph(p) => p.id == node,
        BlockNode::Table(t) => t.rows.iter().any(|r| {
            r.cells
                .iter()
                .any(|c| c.blocks.iter().any(|b| block_holds(b, node)))
        }),
        BlockNode::Sdt(s) => s.blocks.iter().any(|b| block_holds(b, node)),
        _ => false,
    }
}

fn border_edge(style: &str, r: u8, g: u8, b: u8, size_eighth_points: u32) -> BorderEdge {
    BorderEdge {
        style: style.to_owned(),
        size_eighth_points: Some(size_eighth_points.clamp(2, 96)),
        color: Some(RgbColor { r, g, b }),
        space_points: None,
        theme_color: None,
    }
}

fn border_style_token(style: &str) -> Option<&'static str> {
    Some(match style {
        "single" => "single",
        "double" => "double",
        "dotted" => "dotted",
        "dashed" | "dashSmallGap" => "dashed",
        "dotDash" | "dashDotStroked" => "dotDash",
        "dotDotDash" => "dotDotDash",
        _ => return None,
    })
}

fn border_style_or_default(style: Option<&str>) -> Result<&'static str, String> {
    let style = style.unwrap_or("single");
    border_style_token(style).ok_or_else(|| {
        crate::docs::edit::refusal::marked(
            "table.border-style-unknown",
            &format!("\u{201c}{style}\u{201d} isn't a border line style."),
        )
    })
}

fn set_table_borders_preset(bd: &mut TableBorders, edges: &str, mk: impl Fn() -> BorderEdge) {
    let toggle = |slot: &mut Option<BorderEdge>| {
        *slot = if slot.is_none() { Some(mk()) } else { None };
    };
    match edges {
        "none" => {
            bd.top = None;
            bd.bottom = None;
            bd.start = None;
            bd.end = None;
            bd.inside_h = None;
            bd.inside_v = None;
        }
        "box" => {
            bd.top = Some(mk());
            bd.bottom = Some(mk());
            bd.start = Some(mk());
            bd.end = Some(mk());
        }
        "all" => {
            bd.top = Some(mk());
            bd.bottom = Some(mk());
            bd.start = Some(mk());
            bd.end = Some(mk());
            bd.inside_h = Some(mk());
            bd.inside_v = Some(mk());
        }
        "top" => toggle(&mut bd.top),
        "bottom" => toggle(&mut bd.bottom),
        "left" => toggle(&mut bd.start),
        "right" => toggle(&mut bd.end),
        _ => {}
    }
}

fn tab_alignment_from_code(code: u8) -> TabAlignment {
    match code {
        1 => TabAlignment::Center,
        2 => TabAlignment::End,
        3 => TabAlignment::Decimal,
        4 => TabAlignment::Bar,
        5 => TabAlignment::Clear,
        _ => TabAlignment::Start,
    }
}

fn tab_alignment_code(alignment: TabAlignment) -> i32 {
    match alignment {
        TabAlignment::Start => 0,
        TabAlignment::Center => 1,
        TabAlignment::End => 2,
        TabAlignment::Decimal => 3,
        TabAlignment::Bar => 4,
        TabAlignment::Clear => 5,
    }
}

fn slice_bytes(text: &str, from: usize, to: usize) -> String {
    let clamp = |i: usize| {
        let mut i = i.min(text.len());
        while i < text.len() && !text.is_char_boundary(i) {
            i += 1;
        }
        i
    };
    let (a, b) = (clamp(from), clamp(to));
    if a >= b {
        String::new()
    } else {
        text[a..b].to_string()
    }
}

struct ParagraphLink<'a> {
    link: &'a Hyperlink,
    range: ModelRange,
}

fn paragraph_links<'a>(
    notes: &NoteAnchorLengths,
    paragraph: &'a Paragraph,
) -> Vec<ParagraphLink<'a>> {
    fn walk<'a>(
        notes: &NoteAnchorLengths,
        inlines: &'a [InlineNode],
        node: NodeId,
        offset: &mut u32,
        out: &mut Vec<ParagraphLink<'a>>,
    ) {
        for inline in inlines {
            match inline {
                InlineNode::Hyperlink(link) => {
                    let start = *offset;
                    *offset = offset.saturating_add(inlines_anchor_len(notes, &link.inlines));
                    out.push(ParagraphLink {
                        link,
                        range: ModelRange::new(
                            ModelPos::new(node, start),
                            ModelPos::new(node, *offset),
                        ),
                    });
                }
                InlineNode::Revision(revision)
                    if revision
                        .kind
                        .contributes_to(ReviewProjection::FinalWithMarkup) =>
                {
                    walk(notes, &revision.inlines, node, offset, out)
                }
                InlineNode::Revision(_) => {}
                InlineNode::Sdt(sdt) => walk(notes, &sdt.inlines, node, offset, out),
                _ => {
                    *offset = offset.saturating_add(inline_anchor_len(notes, inline));
                }
            }
        }
    }

    let mut links = Vec::new();
    let mut offset = 0;
    walk(
        notes,
        &paragraph.inlines,
        paragraph.id,
        &mut offset,
        &mut links,
    );
    links
}

fn resolve_bookmark(document: &Document, anchor: &str) -> Option<ModelPos> {
    let bookmark = document
        .definitions()
        .bookmarks
        .iter()
        .find_map(|(id, definition)| (definition.name == anchor).then_some(*id))?;

    fn inlines_pos(
        notes: &NoteAnchorLengths,
        inlines: &[InlineNode],
        node: NodeId,
        bookmark: BookmarkId,
        offset: &mut u32,
    ) -> Option<ModelPos> {
        for inline in inlines {
            match inline {
                InlineNode::BookmarkStart(marker) if marker.bookmark == bookmark => {
                    return Some(ModelPos::new(node, *offset));
                }
                InlineNode::Hyperlink(link) => {
                    if let Some(pos) = inlines_pos(notes, &link.inlines, node, bookmark, offset) {
                        return Some(pos);
                    }
                }
                InlineNode::Revision(revision)
                    if revision
                        .kind
                        .contributes_to(ReviewProjection::FinalWithMarkup) =>
                {
                    if let Some(pos) = inlines_pos(notes, &revision.inlines, node, bookmark, offset)
                    {
                        return Some(pos);
                    }
                }
                InlineNode::Revision(revision) => {
                    let mut collapsed = *offset;
                    if let Some(pos) =
                        inlines_pos(notes, &revision.inlines, node, bookmark, &mut collapsed)
                    {
                        return Some(ModelPos::new(pos.node, *offset));
                    }
                }
                InlineNode::Sdt(sdt) => {
                    if let Some(pos) = inlines_pos(notes, &sdt.inlines, node, bookmark, offset) {
                        return Some(pos);
                    }
                }
                InlineNode::Field(field) => {
                    if let Some(pos) = inlines_pos(notes, &field.inlines, node, bookmark, offset) {
                        return Some(pos);
                    }
                }
                _ => {
                    *offset = offset.saturating_add(inline_anchor_len(notes, inline));
                }
            }
        }
        None
    }

    fn blocks_pos(
        notes: &NoteAnchorLengths,
        blocks: &[BlockNode],
        bookmark: BookmarkId,
    ) -> Option<ModelPos> {
        for block in blocks {
            match block {
                BlockNode::Paragraph(paragraph) => {
                    let mut offset = 0;
                    if let Some(pos) = inlines_pos(
                        notes,
                        &paragraph.inlines,
                        paragraph.id,
                        bookmark,
                        &mut offset,
                    ) {
                        return Some(pos);
                    }
                }
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            if let Some(pos) = blocks_pos(notes, &cell.blocks, bookmark) {
                                return Some(pos);
                            }
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    if let Some(pos) = blocks_pos(notes, &sdt.blocks, bookmark) {
                        return Some(pos);
                    }
                }
                BlockNode::AltChunk(_) => {}
            }
        }
        None
    }

    let notes = NoteAnchorLengths::of(document);
    blocks_pos(&notes, document.body(), bookmark)
}

struct ObjectBox {
    root: NodeId,
    subject: NodeId,
    path: Vec<u32>,
    kind: &'static str,
    page: u32,
    rect: Rect,
    rotation_60k: i32,
    anchored: bool,
    capabilities: ObjectCapabilities,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct ObjectCapabilities {
    can_resize: bool,
    can_rotate: bool,
    resize_handles: u8,
    can_move: bool,
    can_move_in_text: bool,
    can_wrap: bool,
    can_delete: bool,
    can_alt_text: bool,
    can_crop: bool,
    can_fill: bool,
    can_stroke: bool,
    can_edit_text: bool,
}

impl ObjectCapabilities {
    const fn in_text(self, directly: bool) -> Self {
        Self {
            can_move_in_text: directly,
            ..self
        }
    }

    const fn inline_image(frame: ObjectFrame) -> Self {
        Self {
            can_resize: frame.handles != 0,
            resize_handles: frame.handles,
            can_rotate: frame.can_rotate,
            can_move_in_text: true,
            can_delete: true,
            can_alt_text: true,
            can_crop: true,
            can_stroke: true,
            ..Self::empty()
        }
    }

    const fn inline_embedded_object(frame: ObjectFrame) -> Self {
        Self {
            can_resize: frame.handles != 0,
            resize_handles: frame.handles,
            can_rotate: frame.can_rotate,
            can_move_in_text: true,
            can_delete: true,
            ..Self::empty()
        }
    }

    const fn inline_text_box(frame: ObjectFrame) -> Self {
        Self {
            can_resize: frame.handles != 0,
            resize_handles: frame.handles,
            can_rotate: frame.can_rotate,
            can_move_in_text: true,
            can_delete: true,
            can_edit_text: true,
            ..Self::empty()
        }
    }

    fn floating(kind: &str, frame: ObjectFrame) -> Self {
        Self {
            can_resize: frame.handles != 0,
            resize_handles: frame.handles,
            can_rotate: frame.can_rotate,
            can_move: true,
            can_wrap: true,
            can_delete: true,
            can_alt_text: kind == "image",
            can_crop: kind == "image",
            can_stroke: kind == "image",
            can_edit_text: kind == "textbox",
            ..Self::empty()
        }
    }

    fn group_child(kind: &str, frame: ObjectFrame) -> Self {
        Self {
            can_resize: frame.handles != 0,
            resize_handles: frame.handles,
            can_rotate: frame.can_rotate,
            can_move: true,
            can_move_in_text: false,
            can_wrap: true,
            can_delete: true,
            can_fill: kind == "shape",
            can_stroke: kind == "shape" || kind == "image",
            can_alt_text: kind == "image",
            can_crop: kind == "image",
            can_edit_text: kind == "textbox",
        }
    }

    const fn group_root(frame: ObjectFrame) -> Self {
        Self {
            can_resize: frame.handles != 0,
            resize_handles: frame.handles,
            can_rotate: frame.can_rotate,
            can_move: true,
            can_wrap: true,
            can_delete: true,
            ..Self::empty()
        }
    }

    const fn empty() -> Self {
        Self {
            can_resize: false,
            resize_handles: 0,
            can_rotate: false,
            can_move: false,
            can_move_in_text: false,
            can_wrap: false,
            can_delete: false,
            can_alt_text: false,
            can_crop: false,
            can_fill: false,
            can_stroke: false,
            can_edit_text: false,
        }
    }

    const fn has(&self, name: &str) -> Option<bool> {
        Some(match name.as_bytes() {
            b"canResize" => self.can_resize,
            b"canRotate" => self.can_rotate,
            b"canMove" => self.can_move,
            b"canMoveInText" => self.can_move_in_text,
            b"canWrap" => self.can_wrap,
            b"canDelete" => self.can_delete,
            b"canAltText" => self.can_alt_text,
            b"canCrop" => self.can_crop,
            b"canFill" => self.can_fill,
            b"canStroke" => self.can_stroke,
            b"canEditText" => self.can_edit_text,
            _ => return None,
        })
    }
}

const OBJECT_CAPABILITY_NAMES: [&str; 11] = [
    "canResize",
    "canRotate",
    "canMove",
    "canWrap",
    "canDelete",
    "canAltText",
    "canCrop",
    "canFill",
    "canStroke",
    "canEditText",
    "canMoveInText",
];

fn capability_refusals(
    kind: &str,
    anchored: bool,
    capabilities: ObjectCapabilities,
) -> BTreeMap<&'static str, &'static str> {
    let mut out = BTreeMap::new();
    for name in OBJECT_CAPABILITY_NAMES {
        if capabilities.has(name) != Some(false) {
            continue;
        }
        let reason = match name {
            "canResize" if kind == "group" => objects::GROUP_RESIZE_INEXACT,
            "canResize" if anchored => objects::FLOAT_RESIZE_INEXACT,
            "canResize" => objects::INLINE_RESIZE_INEXACT,
            "canRotate" => objects::NO_ROTATION,
            "canMove" => objects::NOT_FLOATING_MOVE,
            "canMoveInText" if anchored => inline_move::FLOATS_FREELY,
            "canMoveInText" => inline_move::NOT_DIRECTLY_IN_TEXT,
            "canWrap" => objects::NOT_FLOATING_WRAP,
            "canDelete" => objects::NOT_DELETABLE,
            "canAltText" => objects::NO_ALT_TEXT,
            "canCrop" => objects::NOT_CROPPABLE,
            "canFill" => objects::NOT_FILLABLE,
            "canStroke" => objects::NOT_STROKEABLE,
            "canEditText" => objects::NO_TEXT_STORY,
            _ => objects::CAPABILITY_UNAVAILABLE,
        };
        out.insert(name, reason);
    }
    out
}

const EMU_PER_TWIP: f64 = 635.0;
const EMU_PER_TWIP_I64: i64 = 635;
const MIN_OBJECT_EMU: i64 = 144 * EMU_PER_TWIP_I64;

const INLINE_RESIZE_HANDLES: u8 = u8::MAX;
const FLOAT_RESIZE_HANDLES: u8 = u8::MAX;

const ROTATE_HANDLE_KIND: i32 = 8;

fn rotate_about(x: i32, y: i32, cx: i32, cy: i32, rotation_60k: i32) -> (i32, i32) {
    if rotation_60k == 0 {
        return (x, y);
    }
    let radians = f64::from(rotation_60k) / 60_000.0 * core::f64::consts::PI / 180.0;
    let (sin, cos) = radians.sin_cos();
    let (dx, dy) = (f64::from(x - cx), f64::from(y - cy));
    #[allow(clippy::cast_possible_truncation)]
    let turned = (
        f64::from(cx) + dx * cos - dy * sin,
        f64::from(cy) + dx * sin + dy * cos,
    );
    #[allow(clippy::cast_possible_truncation)]
    (turned.0.round() as i32, turned.1.round() as i32)
}

pub(crate) fn image_part_type(mime: &str) -> Option<(&'static str, &'static str)> {
    crate::docs::command::objects::image_part_type(mime)
}

fn bounded_emu(value: f64, min: i64, max: i64, label: &str) -> Result<i64, JsValue> {
    bounded_emu_reason(value, min, max, label).map_err(to_js)
}

fn bounded_emu_reason(value: f64, min: i64, max: i64, label: &str) -> Result<i64, String> {
    match checked_emu(value, min, max) {
        Ok(emu) => Ok(emu),
        Err(EmuError::NotFinite) => Err(format!("{label} must be finite")),
        Err(EmuError::OutOfBounds) => Err(format!("{label} is out of bounds")),
    }
}

#[derive(Debug, Eq, PartialEq)]
enum EmuError {
    NotFinite,
    OutOfBounds,
}

fn checked_emu(value: f64, min: i64, max: i64) -> Result<i64, EmuError> {
    if !value.is_finite() {
        return Err(EmuError::NotFinite);
    }
    let rounded = value.round();
    if rounded < min as f64 || rounded > max as f64 {
        return Err(EmuError::OutOfBounds);
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok(rounded as i64)
}

fn scale_positive_emu(value: i64, scale: f64) -> Result<i64, JsValue> {
    bounded_emu(value as f64 * scale, 1, MAX_EMU, "scaled extent")
}

fn scale_signed_emu(value: i64, scale: f64) -> Result<i64, JsValue> {
    bounded_emu(value as f64 * scale, -MAX_EMU, MAX_EMU, "scaled offset")
}

fn checked_page_offset(value: f64, label: &str) -> Result<i64, JsValue> {
    bounded_emu(value, -MAX_EMU, MAX_EMU, label)
}

fn page_anchor_at(mut anchor: DrawingAnchor, left_emu: i64, top_emu: i64) -> DrawingAnchor {
    anchor.horizontal = AnchorHorizontal {
        relative_from: HorizontalAnchor::Page,
        position: HorizontalPosition::Offset(left_emu),
    };
    anchor.vertical = AnchorVertical {
        relative_from: VerticalAnchor::Page,
        position: VerticalPosition::Offset(top_emu),
    };
    anchor
}

#[derive(Clone, Copy, Debug)]
struct EmuBounds {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl EmuBounds {
    fn from_rect(left: f64, top: f64, width: f64, height: f64) -> Self {
        Self {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

#[derive(Clone, Copy)]
struct GroupAffine {
    scale_x: f64,
    scale_y: f64,
    tx: f64,
    ty: f64,
}

impl GroupAffine {
    fn from_transform(transform: GroupTransform) -> Self {
        let scale_x = transform.extent.width_emu as f64 / transform.child_extent.width_emu as f64;
        let scale_y = transform.extent.height_emu as f64 / transform.child_extent.height_emu as f64;
        Self {
            scale_x,
            scale_y,
            tx: transform.offset.x_emu as f64 - transform.child_offset.x_emu as f64 * scale_x,
            ty: transform.offset.y_emu as f64 - transform.child_offset.y_emu as f64 * scale_y,
        }
    }

    fn compose(self, transform: GroupTransform) -> Self {
        let inner = Self::from_transform(transform);
        Self {
            scale_x: self.scale_x * inner.scale_x,
            scale_y: self.scale_y * inner.scale_y,
            tx: self.scale_x * inner.tx + self.tx,
            ty: self.scale_y * inner.ty + self.ty,
        }
    }

    fn rect(self, offset: crate::docs::model::v1::PointEmu, extent: Extent) -> EmuBounds {
        EmuBounds::from_rect(
            self.scale_x * offset.x_emu as f64 + self.tx,
            self.scale_y * offset.y_emu as f64 + self.ty,
            self.scale_x * extent.width_emu as f64,
            self.scale_y * extent.height_emu as f64,
        )
    }
}

fn group_content_bounds(
    group: &WordprocessingGroup,
    transform: GroupTransform,
) -> Option<EmuBounds> {
    group_content_bounds_with_mapper(group, GroupAffine::from_transform(transform))
}

fn group_content_bounds_with_mapper(
    group: &WordprocessingGroup,
    mapper: GroupAffine,
) -> Option<EmuBounds> {
    let mut bounds = None;
    for child in &group.children {
        let child_bounds = match child {
            GroupChild::Picture(picture) => mapper.rect(picture.offset, picture.extent),
            GroupChild::TextBox(text_box) => mapper.rect(text_box.offset, text_box.extent),
            GroupChild::Shape(shape) => mapper.rect(shape.offset, shape.extent),
            GroupChild::Group(nested) => {
                let nested_mapper = mapper.compose(nested.transform);
                let Some(nested_bounds) = group_content_bounds_with_mapper(nested, nested_mapper)
                else {
                    continue;
                };
                nested_bounds
            }
        };
        bounds = Some(bounds.map_or(child_bounds, |current: EmuBounds| {
            current.union(child_bounds)
        }));
    }
    bounds
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct ObjectFrame {
    handles: u8,
    rotation_60k: i32,
    can_rotate: bool,
}

fn object_frame_in_blocks(blocks: &[BlockNode], object: NodeId) -> Option<ObjectFrame> {
    let mut found = None;
    visit_frames_in_blocks(blocks, &mut |id, frame| {
        note_carrier_visit();
        if id == object {
            found = Some(frame);
            true
        } else {
            false
        }
    });
    found
}

fn visit_frames_in_blocks(
    blocks: &[BlockNode],
    visit: &mut dyn FnMut(NodeId, ObjectFrame) -> bool,
) -> bool {
    for block in blocks {
        let stop = match block {
            BlockNode::Paragraph(paragraph) => visit_frames_in_inlines(&paragraph.inlines, visit),
            BlockNode::Table(table) => table.rows.iter().any(|row| {
                row.cells
                    .iter()
                    .any(|cell| visit_frames_in_blocks(&cell.blocks, visit))
            }),
            BlockNode::Sdt(sdt) => visit_frames_in_blocks(&sdt.blocks, visit),
            BlockNode::AltChunk(_) => false,
        };
        if stop {
            return true;
        }
    }
    false
}

fn object_resize_handles_any_surface(document: &Document, object: NodeId) -> ObjectFrame {
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| object_frame_in_blocks(blocks, object))
        .unwrap_or_default()
}

fn visit_frames_in_group(
    group: &WordprocessingGroup,
    visit: &mut dyn FnMut(NodeId, ObjectFrame) -> bool,
) -> bool {
    let leaf = |rotation: Option<i32>| ObjectFrame {
        handles: 0,
        rotation_60k: rotation.unwrap_or(0),
        can_rotate: true,
    };
    for child in &group.children {
        let stop = match child {
            GroupChild::Picture(picture) => visit(picture.id, leaf(picture.rotation)),
            GroupChild::Shape(shape) => visit(shape.id, leaf(shape.rotation)),
            GroupChild::TextBox(text_box) => {
                visit(text_box.id, leaf(text_box.rotation))
                    || visit_frames_in_blocks(&text_box.blocks, visit)
            }
            GroupChild::Group(nested) => {
                visit(nested.id, ObjectFrame::default()) || visit_frames_in_group(nested, visit)
            }
        };
        if stop {
            return true;
        }
    }
    false
}

fn visit_frames_in_inlines(
    inlines: &[InlineNode],
    visit: &mut dyn FnMut(NodeId, ObjectFrame) -> bool,
) -> bool {
    for inline in inlines {
        let stop = match inline {
            InlineNode::Drawing(drawing) => visit(
                drawing.id,
                ObjectFrame {
                    handles: INLINE_RESIZE_HANDLES,
                    rotation_60k: drawing.rotation.unwrap_or(0),
                    can_rotate: true,
                },
            ),
            InlineNode::AnchoredDrawing(drawing) => visit(
                drawing.id,
                ObjectFrame {
                    handles: FLOAT_RESIZE_HANDLES,
                    rotation_60k: drawing.rotation.unwrap_or(0),
                    can_rotate: true,
                },
            ),
            InlineNode::EmbeddedObject(embedded) => visit(
                embedded.id,
                ObjectFrame {
                    handles: INLINE_RESIZE_HANDLES,
                    rotation_60k: 0,
                    can_rotate: false,
                },
            ),
            InlineNode::TextBox(text_box) => {
                visit(
                    text_box.id,
                    ObjectFrame {
                        handles: if text_box.anchor.is_some() {
                            FLOAT_RESIZE_HANDLES
                        } else {
                            INLINE_RESIZE_HANDLES
                        },
                        rotation_60k: 0,
                        can_rotate: false,
                    },
                ) || visit_frames_in_blocks(&text_box.blocks, visit)
            }
            InlineNode::Group(group) => {
                visit(
                    group.id,
                    ObjectFrame {
                        handles: if group_resize_supported(group) {
                            FLOAT_RESIZE_HANDLES
                        } else {
                            0
                        },
                        rotation_60k: 0,
                        can_rotate: false,
                    },
                ) || visit_frames_in_group(group, visit)
            }
            other => contained_inlines(other)
                .is_some_and(|nested| visit_frames_in_inlines(nested, visit)),
        };
        if stop {
            return true;
        }
    }
    false
}

fn positive_extent(extent: Extent) -> bool {
    extent.width_emu > 0 && extent.height_emu > 0
}

fn group_resize_supported(group: &WordprocessingGroup) -> bool {
    group.anchor.is_some()
        && positive_extent(group.extent)
        && positive_extent(group.transform.extent)
        && positive_extent(group.transform.child_extent)
        && !group.transform.flip_h
        && !group.transform.flip_v
        && group.transform.rotation.is_none()
        && !group.children.is_empty()
        && group.children.iter().all(group_child_resize_supported)
}

fn group_child_resize_supported(child: &GroupChild) -> bool {
    match child {
        GroupChild::Picture(picture) => positive_extent(picture.extent),
        GroupChild::TextBox(text_box) => {
            positive_extent(text_box.extent)
                && text_box.body_properties.auto_fit != TextBoxAutoFit::Shape
        }
        GroupChild::Shape(shape) => positive_extent(shape.extent),
        GroupChild::Group(nested) => {
            nested.anchor.is_none()
                && positive_extent(nested.extent)
                && positive_extent(nested.transform.extent)
                && positive_extent(nested.transform.child_extent)
                && !nested.transform.flip_h
                && !nested.transform.flip_v
                && nested.transform.rotation.is_none()
                && !nested.children.is_empty()
                && nested.children.iter().all(group_child_resize_supported)
        }
    }
}

fn object_authored_extent(blocks: &[BlockNode], object: NodeId) -> Option<Extent> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(extent) = object_authored_extent_in_inlines(&paragraph.inlines, object)
                {
                    return Some(extent);
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(extent) = object_authored_extent(&cell.blocks, object) {
                            return Some(extent);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(extent) = object_authored_extent(&sdt.blocks, object) {
                    return Some(extent);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn object_authored_extent_any_surface(document: &Document, object: NodeId) -> Option<Extent> {
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| object_authored_extent(blocks, object))
}

fn object_authored_extent_in_inlines(inlines: &[InlineNode], object: NodeId) -> Option<Extent> {
    for inline in inlines {
        match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => return drawing.extent,
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                return Some(drawing.extent);
            }
            InlineNode::TextBox(text_box) => {
                if text_box.id == object {
                    return text_box.extent;
                }
                if let Some(extent) = object_authored_extent(&text_box.blocks, object) {
                    return Some(extent);
                }
            }
            other => {
                if let Some(nested) = contained_inlines(other)
                    && let Some(extent) = object_authored_extent_in_inlines(nested, object)
                {
                    return Some(extent);
                }
            }
        }
    }
    None
}

#[cfg(test)]
fn object_anchor(blocks: &[BlockNode], object: NodeId) -> Option<DrawingAnchor> {
    crate::docs::command::objects::anchor_in_blocks(blocks, object)
}

fn object_anchor_any_surface(document: &Document, object: NodeId) -> Option<DrawingAnchor> {
    let mut found = None;
    for blocks in surface_block_lists(document) {
        let stop = visit_anchors_in_blocks(blocks, &mut |id, anchor| {
            note_carrier_visit();
            if id == object
                && let Some(anchor) = anchor
            {
                found = Some(anchor.clone());
                true
            } else {
                false
            }
        });
        if stop {
            break;
        }
    }
    found
}

fn object_group(blocks: &[BlockNode], object: NodeId) -> Option<&WordprocessingGroup> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(group) = object_group_in_inlines(&paragraph.inlines, object) {
                    return Some(group);
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(group) = object_group(&cell.blocks, object) {
                            return Some(group);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(group) = object_group(&sdt.blocks, object) {
                    return Some(group);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn object_group_in_inlines(inlines: &[InlineNode], object: NodeId) -> Option<&WordprocessingGroup> {
    for inline in inlines {
        match inline {
            InlineNode::Group(group) => {
                if group.id == object {
                    return Some(group);
                }
                if let Some(group) = object_group_in_children(&group.children, object) {
                    return Some(group);
                }
            }
            InlineNode::TextBox(text_box) => {
                if let Some(group) = object_group(&text_box.blocks, object) {
                    return Some(group);
                }
            }
            other => {
                if let Some(nested) = contained_inlines(other)
                    && let Some(group) = object_group_in_inlines(nested, object)
                {
                    return Some(group);
                }
            }
        }
    }
    None
}

fn object_group_in_children(
    children: &[GroupChild],
    object: NodeId,
) -> Option<&WordprocessingGroup> {
    for child in children {
        if let GroupChild::Group(group) = child {
            if group.id == object {
                return Some(group);
            }
            if let Some(group) = object_group_in_children(&group.children, object) {
                return Some(group);
            }
        }
    }
    None
}

fn object_group_any_surface(document: &Document, object: NodeId) -> Option<&WordprocessingGroup> {
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| object_group(blocks, object))
}

#[derive(Clone, Copy)]
struct PlacedParagraph<'a> {
    id: &'a NodeId,
    lines: &'a crate::docs::layout::text::LineLayout,
    box_metrics: &'a crate::docs::layout::block::BoxMetrics,
    left: Twip,
    top: Twip,
}

fn placed_paragraphs(
    placed: &[crate::docs::layout::page::PlacedFragment],
) -> Vec<PlacedParagraph<'_>> {
    fn walk<'a>(
        fragment: &'a BlockFragment,
        left: Twip,
        top: Twip,
        out: &mut Vec<PlacedParagraph<'a>>,
    ) {
        match fragment {
            BlockFragment::Paragraph {
                id,
                lines,
                box_metrics,
                ..
            } => out.push(PlacedParagraph {
                id,
                lines,
                box_metrics,
                left,
                top,
            }),
            BlockFragment::TableRow { cells, .. } => {
                let row_height = fragment.height();
                for cell in cells {
                    if cell.rotation.is_some() {
                        continue;
                    }
                    let cell_left = left + cell.x + cell.margins.start;
                    let box_top = top + cell.cell_spacing.top;
                    let mut block_top =
                        box_top + cell.content_y_offset(cell.box_height(row_height));
                    for block in &cell.blocks {
                        walk(block, cell_left, block_top, out);
                        block_top = block_top + block.height();
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    for fragment in placed {
        walk(
            &fragment.fragment,
            fragment.rect.origin.x,
            fragment.rect.origin.y,
            &mut out,
        );
    }
    out
}

fn collect_para_objects(
    inlines: &[InlineNode],
    definitions: &crate::docs::model::v1::Definitions,
    out: &mut ParagraphObjectNodes,
) {
    collect_para_objects_at(inlines, definitions, out, false);
}

fn collect_para_objects_at(
    inlines: &[InlineNode],
    definitions: &crate::docs::model::v1::Definitions,
    out: &mut ParagraphObjectNodes,
    wrapped: bool,
) {
    let part_of = |media: &crate::docs::model::v1::MediaId| {
        definitions
            .media
            .get(media)
            .map(|media| media.part_name.clone())
    };
    for inline in inlines {
        if wrapped
            && matches!(
                inline,
                InlineNode::Drawing(_) | InlineNode::EmbeddedObject(_) | InlineNode::TextBox(_)
            )
        {
            out.wrapped.push(inline.id());
        }
        match inline {
            InlineNode::Drawing(drawing) => {
                out.images.push(InlineImageNode {
                    node: drawing.id,
                    media: part_of(&drawing.media),
                    embedded_kind: None,
                });
            }
            InlineNode::EmbeddedObject(object) => {
                if object.kind == EmbeddedKind::Chart {
                    out.charts.push(object.id);
                }
                if let Some(preview) = object.preview {
                    out.images.push(InlineImageNode {
                        node: object.id,
                        media: part_of(&preview),
                        embedded_kind: Some(embedded_object_kind(&object.kind)),
                    });
                }
            }
            InlineNode::TextBox(text_box) if text_box.anchor.is_none() => {
                out.text_boxes.push(text_box.id);
            }
            InlineNode::TextBox(_) | InlineNode::AnchoredDrawing(_) | InlineNode::Group(_) => {}
            InlineNode::Hyperlink(hyperlink) => {
                collect_para_objects_at(&hyperlink.inlines, definitions, out, true);
            }
            InlineNode::Revision(revision) => {
                collect_para_objects_at(&revision.inlines, definitions, out, true);
            }
            InlineNode::Sdt(sdt) => {
                collect_para_objects_at(&sdt.inlines, definitions, out, true);
            }
            InlineNode::Field(field) => {
                collect_para_objects_at(&field.inlines, definitions, out, true);
            }
            InlineNode::Run(_)
            | InlineNode::Tab(_)
            | InlineNode::PositionalTab(_)
            | InlineNode::Break(_)
            | InlineNode::Symbol(_)
            | InlineNode::NoteReference(_)
            | InlineNode::NoteNumberMark(_)
            | InlineNode::Math(_)
            | InlineNode::HorizontalRule(_)
            | InlineNode::NoBreakHyphen(_)
            | InlineNode::SoftHyphen(_)
            | InlineNode::CommentReference(_)
            | InlineNode::CommentRangeStart(_)
            | InlineNode::CommentRangeEnd(_)
            | InlineNode::BookmarkStart(_)
            | InlineNode::BookmarkEnd(_)
            | InlineNode::FieldRangeStart(_)
            | InlineNode::FieldRangeEnd(_)
            | InlineNode::MoveRangeStart(_)
            | InlineNode::MoveRangeEnd(_) => {}
        }
    }
}

#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct ObjectHitPayload {
    root: String,
    subject: String,
    path: Vec<u32>,
    kind: &'static str,
    page: u32,
    rect: [i32; 5],
    anchored: bool,
    capabilities: ObjectCapabilities,
    locks_aspect_ratio: bool,
}

#[wasm_bindgen]
impl ObjectHitPayload {
    #[wasm_bindgen(getter, js_name = locksAspectRatio)]
    #[must_use]
    pub fn locks_aspect_ratio(&self) -> bool {
        self.locks_aspect_ratio
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn node(&self) -> String {
        self.subject.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn root(&self) -> String {
        self.root.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn subject(&self) -> String {
        self.subject.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn path(&self) -> Vec<u32> {
        self.path.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn surface(&self) -> String {
        "body".to_owned()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn kind(&self) -> String {
        self.kind.to_string()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn page(&self) -> u32 {
        self.page
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn rect(&self) -> Vec<i32> {
        self.rect.to_vec()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn anchored(&self) -> bool {
        self.anchored
    }

    #[wasm_bindgen(getter, js_name = canResize)]
    #[must_use]
    pub fn can_resize(&self) -> bool {
        self.capabilities.can_resize
    }

    #[wasm_bindgen(getter, js_name = canRotate)]
    #[must_use]
    pub fn can_rotate(&self) -> bool {
        self.capabilities.can_rotate
    }

    #[wasm_bindgen(getter, js_name = canMove)]
    #[must_use]
    pub fn can_move(&self) -> bool {
        self.capabilities.can_move
    }

    #[wasm_bindgen(getter, js_name = canMoveInText)]
    #[must_use]
    pub fn can_move_in_text(&self) -> bool {
        self.capabilities.can_move_in_text
    }

    #[wasm_bindgen(getter, js_name = canWrap)]
    #[must_use]
    pub fn can_wrap(&self) -> bool {
        self.capabilities.can_wrap
    }

    #[wasm_bindgen(getter, js_name = canDelete)]
    #[must_use]
    pub fn can_delete(&self) -> bool {
        self.capabilities.can_delete
    }

    #[wasm_bindgen(getter, js_name = canAltText)]
    #[must_use]
    pub fn can_alt_text(&self) -> bool {
        self.capabilities.can_alt_text
    }

    #[wasm_bindgen(getter, js_name = canCrop)]
    #[must_use]
    pub fn can_crop(&self) -> bool {
        self.capabilities.can_crop
    }

    #[wasm_bindgen(getter, js_name = capabilityReasons)]
    #[must_use]
    pub fn capability_reasons(&self) -> String {
        serde_json::to_string(&capability_refusals(
            self.kind,
            self.anchored,
            self.capabilities,
        ))
        .unwrap_or_else(|_| "{}".to_owned())
    }

    #[wasm_bindgen(getter, js_name = canFill)]
    #[must_use]
    pub fn can_fill(&self) -> bool {
        self.capabilities.can_fill
    }

    #[wasm_bindgen(getter, js_name = canStroke)]
    #[must_use]
    pub fn can_stroke(&self) -> bool {
        self.capabilities.can_stroke
    }

    #[wasm_bindgen(getter, js_name = canEditText)]
    #[must_use]
    pub fn can_edit_text(&self) -> bool {
        self.capabilities.can_edit_text
    }
}

#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct HitPayload {
    node: String,
    offset: u32,
    zone: &'static str,
}

#[wasm_bindgen]
impl HitPayload {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn node(&self) -> String {
        self.node.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn offset(&self) -> u32 {
        self.offset
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn zone(&self) -> String {
        self.zone.to_string()
    }
}

#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct RunningHitPayload {
    node: String,
    offset: u32,
    band: String,
}

#[wasm_bindgen]
impl RunningHitPayload {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn node(&self) -> String {
        self.node.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn offset(&self) -> u32 {
        self.offset
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn band(&self) -> String {
        self.band.clone()
    }
}

#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct LinkHit {
    kind: &'static str,
    url: String,
    anchor: String,
    tooltip: String,
    start_node: String,
    start_offset: u32,
    end_node: String,
    end_offset: u32,
    target_node: String,
    target_offset: u32,
    target_page: u32,
}

#[wasm_bindgen]
impl LinkHit {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn kind(&self) -> String {
        self.kind.to_owned()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn url(&self) -> String {
        self.url.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn anchor(&self) -> String {
        self.anchor.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn tooltip(&self) -> String {
        self.tooltip.clone()
    }

    #[wasm_bindgen(getter, js_name = startNode)]
    #[must_use]
    pub fn start_node(&self) -> String {
        self.start_node.clone()
    }

    #[wasm_bindgen(getter, js_name = startOffset)]
    #[must_use]
    pub fn start_offset(&self) -> u32 {
        self.start_offset
    }

    #[wasm_bindgen(getter, js_name = endNode)]
    #[must_use]
    pub fn end_node(&self) -> String {
        self.end_node.clone()
    }

    #[wasm_bindgen(getter, js_name = endOffset)]
    #[must_use]
    pub fn end_offset(&self) -> u32 {
        self.end_offset
    }

    #[wasm_bindgen(getter, js_name = targetNode)]
    #[must_use]
    pub fn target_node(&self) -> String {
        self.target_node.clone()
    }

    #[wasm_bindgen(getter, js_name = targetOffset)]
    #[must_use]
    pub fn target_offset(&self) -> u32 {
        self.target_offset
    }

    #[wasm_bindgen(getter, js_name = targetPage)]
    #[must_use]
    pub fn target_page(&self) -> u32 {
        self.target_page
    }
}

fn cell_in_table(table: &Table, cell: NodeId) -> Option<&TableCell> {
    table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .find(|candidate| candidate.id == cell)
}

fn cell_range_anchors(table: &Table, range: &CellRange) -> Vec<NodeId> {
    range
        .cells()
        .iter()
        .filter_map(|id| cell_in_table(table, *id).and_then(first_paragraph_of_cell))
        .collect()
}

#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct CellRangeInfo {
    found: bool,
    table: String,
    first_row: u32,
    last_row: u32,
    first_column: u32,
    last_column: u32,
    cells: u32,
    expanded: bool,
    reason: String,
}

impl CellRangeInfo {
    fn of(table: NodeId, range: &CellRange) -> Self {
        Self {
            found: true,
            table: table.to_string(),
            first_row: range.first_row() as u32,
            last_row: range.last_row() as u32,
            first_column: range.first_column() as u32,
            last_column: range.last_column() as u32,
            cells: range.cells().len() as u32,
            expanded: range.expanded(),
            reason: String::new(),
        }
    }

    fn refused(message: String) -> Self {
        let (text, _) = crate::docs::edit::refusal::split(&message);
        let reason = text
            .strip_prefix(crate::docs::edit::refusal::MARKER)
            .unwrap_or(text)
            .to_owned();
        Self {
            found: false,
            table: String::new(),
            first_row: 0,
            last_row: 0,
            first_column: 0,
            last_column: 0,
            cells: 0,
            expanded: false,
            reason,
        }
    }
}

#[wasm_bindgen]
impl CellRangeInfo {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn found(&self) -> bool {
        self.found
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn table(&self) -> String {
        self.table.clone()
    }

    #[wasm_bindgen(getter, js_name = firstRow)]
    #[must_use]
    pub fn first_row(&self) -> u32 {
        self.first_row
    }

    #[wasm_bindgen(getter, js_name = lastRow)]
    #[must_use]
    pub fn last_row(&self) -> u32 {
        self.last_row
    }

    #[wasm_bindgen(getter, js_name = firstColumn)]
    #[must_use]
    pub fn first_column(&self) -> u32 {
        self.first_column
    }

    #[wasm_bindgen(getter, js_name = lastColumn)]
    #[must_use]
    pub fn last_column(&self) -> u32 {
        self.last_column
    }

    #[wasm_bindgen(getter, js_name = rowCount)]
    #[must_use]
    pub fn row_count(&self) -> u32 {
        if self.found {
            self.last_row - self.first_row + 1
        } else {
            0
        }
    }

    #[wasm_bindgen(getter, js_name = columnCount)]
    #[must_use]
    pub fn column_count(&self) -> u32 {
        if self.found {
            self.last_column - self.first_column + 1
        } else {
            0
        }
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn cells(&self) -> u32 {
        self.cells
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn expanded(&self) -> bool {
        self.expanded
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn reason(&self) -> String {
        self.reason.clone()
    }
}

#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct TableInfo {
    found: bool,
    table: String,
    row: u32,
    column: u32,
    rows: u32,
    columns: u32,
    regular: bool,
    merged: bool,
    grid_column: u32,
    resizable_column_boundaries: Vec<u32>,
    header_row: bool,
    column_width_twips: i32,
    table_width_twips: i32,
    table_indent_twips: i32,
    fixed_layout: bool,
    row_height_twips: i32,
    row_height_rule: String,
    cell_margin_twips: i32,
    cell_spacing_twips: i32,
    alignment: String,
    caption: String,
    description: String,
}

impl TableInfo {
    fn none() -> Self {
        Self {
            found: false,
            table: String::new(),
            row: 0,
            column: 0,
            rows: 0,
            columns: 0,
            regular: false,
            merged: false,
            grid_column: 0,
            resizable_column_boundaries: Vec::new(),
            header_row: false,
            column_width_twips: -1,
            table_width_twips: -1,
            table_indent_twips: 0,
            fixed_layout: false,
            row_height_twips: -1,
            row_height_rule: String::new(),
            cell_margin_twips: -1,
            cell_spacing_twips: -1,
            alignment: "left".to_owned(),
            caption: String::new(),
            description: String::new(),
        }
    }
}

#[wasm_bindgen]
impl TableInfo {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn found(&self) -> bool {
        self.found
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn table(&self) -> String {
        self.table.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn row(&self) -> u32 {
        self.row
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn column(&self) -> u32 {
        self.column
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn rows(&self) -> u32 {
        self.rows
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn columns(&self) -> u32 {
        self.columns
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn regular(&self) -> bool {
        self.regular
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn merged(&self) -> bool {
        self.merged
    }

    #[wasm_bindgen(getter, js_name = gridColumn)]
    #[must_use]
    pub fn grid_column(&self) -> u32 {
        self.grid_column
    }

    #[wasm_bindgen(getter, js_name = resizableColumnBoundaries)]
    #[must_use]
    pub fn resizable_column_boundaries(&self) -> Vec<u32> {
        self.resizable_column_boundaries.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn caption(&self) -> String {
        self.caption.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn description(&self) -> String {
        self.description.clone()
    }

    #[wasm_bindgen(getter, js_name = headerRow)]
    #[must_use]
    pub fn header_row(&self) -> bool {
        self.header_row
    }

    #[wasm_bindgen(getter, js_name = columnWidthTwips)]
    #[must_use]
    pub fn column_width_twips(&self) -> i32 {
        self.column_width_twips
    }

    #[wasm_bindgen(getter, js_name = tableWidthTwips)]
    #[must_use]
    pub fn table_width_twips(&self) -> i32 {
        self.table_width_twips
    }

    #[wasm_bindgen(getter, js_name = tableIndentTwips)]
    #[must_use]
    pub fn table_indent_twips(&self) -> i32 {
        self.table_indent_twips
    }

    #[wasm_bindgen(getter, js_name = fixedLayout)]
    #[must_use]
    pub fn fixed_layout(&self) -> bool {
        self.fixed_layout
    }

    #[wasm_bindgen(getter, js_name = rowHeightTwips)]
    #[must_use]
    pub fn row_height_twips(&self) -> i32 {
        self.row_height_twips
    }

    #[wasm_bindgen(getter, js_name = rowHeightRule)]
    #[must_use]
    pub fn row_height_rule(&self) -> String {
        self.row_height_rule.clone()
    }

    #[wasm_bindgen(getter, js_name = cellMarginTwips)]
    #[must_use]
    pub fn cell_margin_twips(&self) -> i32 {
        self.cell_margin_twips
    }

    #[wasm_bindgen(getter, js_name = cellSpacingTwips)]
    #[must_use]
    pub fn cell_spacing_twips(&self) -> i32 {
        self.cell_spacing_twips
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn alignment(&self) -> String {
        self.alignment.clone()
    }
}

#[wasm_bindgen(js_name = PageSize)]
#[derive(Clone, Copy, Debug)]
pub struct PageSize {
    width_twip: i32,
    height_twip: i32,
}

#[wasm_bindgen(js_class = PageSize)]
impl PageSize {
    #[wasm_bindgen(getter, js_name = widthTwip)]
    #[must_use]
    pub fn width_twip(&self) -> i32 {
        self.width_twip
    }

    #[wasm_bindgen(getter, js_name = heightTwip)]
    #[must_use]
    pub fn height_twip(&self) -> i32 {
        self.height_twip
    }
}

#[wasm_bindgen]
#[derive(Debug)]
pub struct PageBitmap {
    width_px: u32,
    height_px: u32,
    rgba: Vec<u8>,
}

#[wasm_bindgen]
impl PageBitmap {
    #[wasm_bindgen(getter, js_name = widthPx)]
    #[must_use]
    pub fn width_px(&self) -> u32 {
        self.width_px
    }

    #[wasm_bindgen(getter, js_name = heightPx)]
    #[must_use]
    pub fn height_px(&self) -> u32 {
        self.height_px
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn rgba(&self) -> Clamped<Vec<u8>> {
        Clamped(self.rgba.clone())
    }
}

fn open_document(bytes: &[u8]) -> Result<WasmDocument, String> {
    open_document_as(bytes, FormatSelection::Auto)
}

fn open_document_as(bytes: &[u8], selection: FormatSelection) -> Result<WasmDocument, String> {
    open_document_bounded(bytes, selection, MAX_WHOLE_LAYOUT_BLOCKS)
}

fn paginate_whole_cached(
    document: &Document,
    shaper: &ParleyShaper,
    cache: &mut GalleyCache,
    review_view: ReviewView,
    view: LayoutView,
    folds: &FoldSet,
) -> PaginatedLayout {
    paginate_document_after_edit_folded(
        document,
        shaper,
        cache,
        &DirtySet::everything(),
        review_view,
        None,
        view,
        folds,
    )
    .layout
}

fn open_document_bounded(
    bytes: &[u8],
    selection: FormatSelection,
    whole_layout_ceiling: usize,
) -> Result<WasmDocument, String> {
    if let Some(refusal) = viewer_admission_error(bytes) {
        return Err(refusal);
    }
    let package = snapshot_package::read_snapshot_package(bytes)?;
    if package.is_some()
        && matches!(&selection, FormatSelection::Explicit(format) if format.as_str() != crate::docs::io::formats::NORMALIZED_JSON)
    {
        return Err("A shared snapshot contains normalized JSON.".to_owned());
    }
    let import_bytes = package.as_ref().map_or(bytes, |p| p.document.as_bytes());
    let registry = builtin_registry_with_limits(viewer_limits(), viewer_text_limits());
    let mut imported = registry
        .import(
            DetectionRequest {
                bytes: import_bytes,
                selection,
                file_name_hint: None,
                mime_hint: None,
            },
            true,
        )
        .map_err(|error| format!("import document: {error}"))?;
    if let Some(package) = package {
        for (id, data) in package.resources {
            imported.resources.insert(id, data);
        }
    }
    session_from_import(imported, whole_layout_ceiling)
}

fn session_from_import(
    imported: crate::docs::io::ImportArtifact,
    whole_layout_ceiling: usize,
) -> Result<WasmDocument, String> {
    let blocks = count_blocks(imported.document.body());
    if blocks > MAX_VIEWER_BLOCKS {
        return Err(too_many_blocks(blocks));
    }
    let windowed = blocks > whole_layout_ceiling;
    let source_format = imported.format.format.as_str().to_owned();
    let mut report = imported.report;
    let document = imported.document;
    let resources = imported.resources;
    let source = imported.source;

    let shaper = ParleyShaper::new();
    let embedded_fonts = register_embedded_fonts(&shaper, &document, |part| resources.get(part));
    report_embedded_font_failures(&mut report, &embedded_fonts);
    let import_report_json = compatibility_report_json(&report)?;
    let folds = if windowed {
        FoldSet::new()
    } else {
        saved_folds(&document)
    };
    let mut galley_cache = GalleyCache::new();
    let layout = if windowed {
        match WindowedBody::open(&document, &shaper) {
            Ok(body) => BodyLayout::Windowed(Box::new(body)),
            Err(reason) => {
                return Err(not_windowable_refusal(blocks, reason, whole_layout_ceiling));
            }
        }
    } else {
        BodyLayout::Whole(paginate_whole_cached(
            &document,
            &shaper,
            &mut galley_cache,
            ReviewView::Editing,
            LayoutView::Paged,
            &folds,
        ))
    };
    let default_config = document_page_config(&document);

    let mut edit_ids = IdGenerator::new(IdSpace::local(IdSpace::of_document(document.id())).get());
    edit_ids.reserve_through(document.highest_counter_in(IdSpace::new(edit_ids.namespace())));
    let revision_ids = RevisionIdAllocator::from_document(&document);

    let saved_styles = document
        .definitions()
        .styles
        .iter()
        .map(|(id, style)| (*id, style.clone()))
        .collect();
    Ok(WasmDocument {
        edit_context: EditContext::Body,
        document,
        layout,
        markup_layout: None,
        shaper,
        resources,
        format_state: FormatState {
            source_format,
            source: Some(source),
            import_report_json,
        },
        default_config,
        edit_ids,
        log: RevisionLog::default(),
        next_transaction: 0,
        typing_history: None,
        editing_a_form_field: false,
        form_roles: form_roles::FormRoles::default(),
        capabilities: Capabilities::local(),
        revision_ids,
        revision: 0,
        galley_cache,
        stats: core::cell::RefCell::default(),
        saved_styles,
        bullet_list: None,
        numbered_list: None,
        checklist_unchecked: None,
        checklist_checked: None,
        active_author: None,
        paragraph_tracking: None,
        marks: FormattingMarks::default(),
        folds,
        layout_view: LayoutView::Paged,
        reflow_table_scroll: BTreeMap::new(),
    })
}

fn saved_folds(document: &Document) -> FoldSet {
    document
        .body()
        .iter()
        .filter_map(|block| match block {
            BlockNode::Paragraph(paragraph) => paragraph
                .properties
                .get()
                .collapsed
                .unwrap_or(false)
                .then_some(paragraph.id),
            _ => None,
        })
        .collect()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CompatibilityReportJson<'a> {
    entries: Vec<CompatibilityEntryJson<'a>>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CompatibilityEntryJson<'a> {
    feature: &'a str,
    occurrences: u32,
    location: CompatibilityLocationJson<'a>,
    model_outcome: &'static str,
    retention_outcome: &'static str,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CompatibilityLocationJson<'a> {
    part_name: Option<&'a str>,
    namespace: Option<&'a str>,
    local_name: Option<&'a str>,
    attribute_name: Option<&'a str>,
}

fn report_embedded_font_failures(
    report: &mut IoCompatibilityReport,
    outcome: &EmbeddedFontOutcome,
) {
    for failure in &outcome.failures {
        report.entries.push(IoCompatibilityEntry {
            feature: format!("docx.font.embedded.{}", failure.error.as_str()),
            occurrences: 1,
            location: IoFeatureLocation {
                part_name: Some(failure.part_name.clone()),
                namespace: None,
                local_name: Some(failure.slot.to_owned()),
                attribute_name: None,
            },
            model_outcome: IoModelOutcome::Degraded,
            retention_outcome: IoRetentionOutcome::Preserved,
        });
    }
}

fn compatibility_report_json(report: &IoCompatibilityReport) -> Result<String, String> {
    let entries = report
        .entries
        .iter()
        .map(|entry| CompatibilityEntryJson {
            feature: &entry.feature,
            occurrences: entry.occurrences,
            location: CompatibilityLocationJson {
                part_name: entry.location.part_name.as_deref(),
                namespace: entry.location.namespace.as_deref(),
                local_name: entry.location.local_name.as_deref(),
                attribute_name: entry.location.attribute_name.as_deref(),
            },
            model_outcome: match entry.model_outcome {
                IoModelOutcome::Mapped => "mapped",
                IoModelOutcome::Degraded => "degraded",
                IoModelOutcome::Omitted => "omitted",
            },
            retention_outcome: match entry.retention_outcome {
                IoRetentionOutcome::Preserved => "preserved",
                IoRetentionOutcome::NotRetained => "not_retained",
                IoRetentionOutcome::Blocked => "blocked",
                IoRetentionOutcome::Rejected => "rejected",
                IoRetentionOutcome::NotApplicable => "not_applicable",
            },
        })
        .collect();
    serde_json::to_string(&CompatibilityReportJson { entries })
        .map_err(|error| format!("serialize compatibility report: {error}"))
}

#[wasm_bindgen]
extern "C" {
    type RefusalError;

    #[wasm_bindgen(method, setter = code)]
    fn set_code(this: &RefusalError, code: &str);
}

#[cfg(not(target_arch = "wasm32"))]
std::thread_local! {
    static LAST_NATIVE_ERROR: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(not(target_arch = "wasm32"))]
pub fn take_last_error() -> String {
    LAST_NATIVE_ERROR
        .with(|slot| slot.borrow_mut().take())
        .unwrap_or_else(|| "Document operation failed.".to_owned())
}

/// Turns an engine error into a thrown JS `Error`. A refusal arrives as
/// `refused: <sentence>\u{1f}<code>` and leaves with the sentence as `message`
/// and the code as `code`, so the page can show it in the reader's language.
#[cfg(target_arch = "wasm32")]
fn to_js(message: String) -> JsValue {
    let (text, code) = crate::docs::edit::refusal::split(&message);
    let error: JsValue = JsError::new(text).into();
    if let Some(code) = code {
        error.unchecked_ref::<RefusalError>().set_code(code);
    }
    error
}

#[cfg(not(target_arch = "wasm32"))]
fn to_js(message: String) -> JsValue {
    let (text, _code) = crate::docs::edit::refusal::split(&message);
    LAST_NATIVE_ERROR.with(|slot| {
        *slot.borrow_mut() = Some(text.to_owned());
    });
    JsValue::NULL
}

#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct ShapeFormat {
    pub fill: Option<String>,
    pub outline: Option<String>,
    #[wasm_bindgen(js_name = outlineWidthEmu)]
    pub outline_width_emu: Option<f64>,
    #[wasm_bindgen(js_name = outlineDash)]
    pub outline_dash: Option<String>,
    #[wasm_bindgen(js_name = headEnd)]
    pub head_end: Option<String>,
    #[wasm_bindgen(js_name = tailEnd)]
    pub tail_end: Option<String>,
}

fn dash_token(stroke: ShapeStroke) -> String {
    stroke
        .dash
        .and_then(|dash| serde_json::to_value(dash).ok())
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "solid".to_owned())
}

fn line_end_token(end: Option<LineEnd>) -> String {
    end.and_then(|end| serde_json::to_value(end.kind).ok())
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "none".to_owned())
}

fn hex_of(color: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

fn new_object_anchor() -> DrawingAnchor {
    DrawingAnchor {
        horizontal: AnchorHorizontal {
            relative_from: HorizontalAnchor::Column,
            position: HorizontalPosition::Offset(0),
        },
        vertical: AnchorVertical {
            relative_from: VerticalAnchor::Paragraph,
            position: VerticalPosition::Offset(0),
        },
        wrap: WrapMode::Square,
        wrap_text: None,
        wrap_distances: crate::docs::model::v1::WrapDistances::default(),
        behind_doc: false,
        wrap_polygon: None,
        allow_overlap: true,
    }
}

const fn band_name(band: RunningBand) -> &'static str {
    match band {
        RunningBand::Header => "header",
        RunningBand::Footer => "footer",
    }
}

fn running_region(region: &str) -> Option<RunningRegion> {
    match region {
        "header" => Some(RunningRegion::Header),
        "footer" => Some(RunningRegion::Footer),
        _ => None,
    }
}

const SHAPE_OUTLINE_NOT_A_SHAPE: &str = refused!(
    "shape.outline-not-a-shape",
    "Only a shape or a picture has an outline to style."
);

const SHAPE_FILL_NOT_A_SHAPE: &str = refused!(
    "shape.fill-not-a-shape",
    "Only a shape has a fill. A picture's look is its image."
);

fn outline_token<T: serde::de::DeserializeOwned>(token: &str) -> Result<T, String> {
    serde_json::from_value(serde_json::Value::String(token.to_owned()))
        .map_err(|_| format!("unknown outline style {token:?}"))
}

fn shape_rgba(hex: &str) -> Result<Rgba, JsValue> {
    let rgb = parse_hex_color(hex).ok_or_else(|| to_js(format!("invalid color: {hex}")))?;
    Ok(Rgba {
        r: rgb.r,
        g: rgb.g,
        b: rgb.b,
        a: 255,
    })
}

fn parse_hex_color(hex: &str) -> Option<RgbColor> {
    crate::docs::command::format::parse_color(hex)
}

fn parse_underline_style(style: &str) -> Result<Option<UnderlineStyle>, String> {
    match style {
        "single" => Ok(None),
        "double" => Ok(Some(UnderlineStyle::Double)),
        "thick" => Ok(Some(UnderlineStyle::Thick)),
        "dotted" => Ok(Some(UnderlineStyle::Dotted)),
        "dashed" => Ok(Some(UnderlineStyle::Dashed)),
        "dotDash" => Ok(Some(UnderlineStyle::DotDash)),
        "wavy" => Ok(Some(UnderlineStyle::Wavy)),
        "words" => Ok(Some(UnderlineStyle::Words)),
        _ => Err(format!("unknown underline style: {style}")),
    }
}

fn underline_style_name(style: UnderlineStyle) -> String {
    match style {
        UnderlineStyle::Single => "single",
        UnderlineStyle::Double => "double",
        UnderlineStyle::Thick => "thick",
        UnderlineStyle::Dotted => "dotted",
        UnderlineStyle::Dashed => "dashed",
        UnderlineStyle::DotDash => "dotDash",
        UnderlineStyle::Wavy => "wavy",
        UnderlineStyle::Words => "words",
    }
    .to_owned()
}

fn parse_highlight(name: &str) -> HighlightColor {
    crate::docs::command::format::parse_highlight(name).unwrap_or(HighlightColor::None)
}

#[allow(clippy::too_many_arguments)]
fn review_format_delta(
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    size_half_points: Option<u32>,
    color: Option<String>,
    highlight: Option<String>,
    vert_align: Option<String>,
    font: Option<String>,
) -> FormatDelta {
    FormatDelta {
        bold,
        italic,
        underline,
        underline_style: None,
        underline_color: None,
        strike,
        color: color.as_deref().and_then(parse_hex_color),
        highlight: highlight.as_deref().map(parse_highlight),
        size_half_points,
        vertical_alignment: vert_align.as_deref().map(|value| match value {
            "super" => VerticalAlignment::Superscript,
            "sub" => VerticalAlignment::Subscript,
            _ => VerticalAlignment::Baseline,
        }),
        font,
        rtl: None,
        character: None,
    }
}

fn node_id(node: &str) -> Result<NodeId, JsValue> {
    node_id_msg(node).map_err(to_js)
}

fn node_id_msg(node: &str) -> Result<NodeId, String> {
    NodeId::from_str(node).map_err(|_| format!("invalid node id: {node}"))
}

fn first_paragraph_of_row(row: &TableRow) -> Option<NodeId> {
    row.cells.first().and_then(first_paragraph_of_cell)
}

fn first_pos_of_block(block: &BlockNode) -> Pos {
    match block {
        BlockNode::Paragraph(p) => Pos::new(p.id, 0),
        BlockNode::Table(t) => t
            .rows
            .first()
            .and_then(first_paragraph_of_row)
            .map_or_else(|| Pos::new(t.id, 0), |p| Pos::new(p, 0)),
        BlockNode::Sdt(s) => s
            .blocks
            .iter()
            .find_map(|b| match b {
                BlockNode::Paragraph(p) => Some(Pos::new(p.id, 0)),
                _ => None,
            })
            .unwrap_or_else(|| Pos::new(s.id, 0)),
        BlockNode::AltChunk(a) => Pos::new(a.id, 0),
    }
}

fn object_crop_for_blocks(blocks: &[BlockNode], id: NodeId) -> Option<Option<CropRect>> {
    fn inlines(items: &[InlineNode], id: NodeId) -> Option<Option<CropRect>> {
        for inline in items {
            match inline {
                InlineNode::Drawing(drawing) if drawing.id == id => return Some(drawing.crop),
                InlineNode::AnchoredDrawing(drawing) if drawing.id == id => {
                    return Some(drawing.crop);
                }
                InlineNode::Group(group) => {
                    if let Some(found) = group_crop(&group.children, id) {
                        return Some(found);
                    }
                }
                InlineNode::TextBox(text_box) => {
                    if let Some(found) = object_crop_for_blocks(&text_box.blocks, id) {
                        return Some(found);
                    }
                }
                other => {
                    if let Some(nested) = contained_inlines(other)
                        && let Some(found) = inlines(nested, id)
                    {
                        return Some(found);
                    }
                }
            }
        }
        None
    }
    fn group_crop(children: &[GroupChild], id: NodeId) -> Option<Option<CropRect>> {
        for child in children {
            match child {
                GroupChild::Picture(picture) if picture.id == id => return Some(picture.crop),
                GroupChild::Group(group) => {
                    if let Some(found) = group_crop(&group.children, id) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(found) = inlines(&paragraph.inlines, id) {
                    return Some(found);
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(found) = object_crop_for_blocks(&cell.blocks, id) {
                            return Some(found);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(found) = object_crop_for_blocks(&sdt.blocks, id) {
                    return Some(found);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn first_pos_of_blocks(blocks: &[BlockNode]) -> Option<Pos> {
    blocks.first().map(first_pos_of_block)
}

fn first_pos_of_text_box(blocks: &[BlockNode], node: NodeId) -> Option<Pos> {
    fn in_inlines(inlines: &[InlineNode], node: NodeId) -> Option<Pos> {
        for inline in inlines {
            let found = match inline {
                InlineNode::TextBox(text_box) if text_box.id == node => {
                    first_pos_of_blocks(&text_box.blocks)
                }
                InlineNode::TextBox(text_box) => in_blocks(&text_box.blocks, node),
                InlineNode::Hyperlink(link) => in_inlines(&link.inlines, node),
                InlineNode::Field(field) => in_inlines(&field.inlines, node),
                InlineNode::Revision(revision) => in_inlines(&revision.inlines, node),
                InlineNode::Sdt(sdt) => in_inlines(&sdt.inlines, node),
                InlineNode::Group(group) => in_group(&group.children, node),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    fn in_group(children: &[GroupChild], node: NodeId) -> Option<Pos> {
        for child in children {
            let found = match child {
                GroupChild::TextBox(text_box) if text_box.id == node => {
                    first_pos_of_blocks(&text_box.blocks)
                }
                GroupChild::TextBox(text_box) => in_blocks(&text_box.blocks, node),
                GroupChild::Group(group) => in_group(&group.children, node),
                GroupChild::Picture(_) | GroupChild::Shape(_) => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    fn in_blocks(blocks: &[BlockNode], node: NodeId) -> Option<Pos> {
        for block in blocks {
            let found = match block {
                BlockNode::Paragraph(paragraph) => in_inlines(&paragraph.inlines, node),
                BlockNode::Table(table) => table.rows.iter().find_map(|row| {
                    row.cells
                        .iter()
                        .find_map(|cell| in_blocks(&cell.blocks, node))
                }),
                BlockNode::Sdt(sdt) => in_blocks(&sdt.blocks, node),
                BlockNode::AltChunk(_) => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    in_blocks(blocks, node)
}

fn first_paragraph_of_cell(cell: &TableCell) -> Option<NodeId> {
    cell.blocks.iter().find_map(|b| match b {
        BlockNode::Paragraph(p) => Some(p.id),
        _ => None,
    })
}

fn first_paragraph_of_cell_id(blocks: &[BlockNode], cell_id: NodeId) -> Option<NodeId> {
    for block in blocks {
        match block {
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if cell.id == cell_id {
                            return first_paragraph_of_cell(cell);
                        }
                        if let Some(paragraph) = first_paragraph_of_cell_id(&cell.blocks, cell_id) {
                            return Some(paragraph);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(paragraph) = first_paragraph_of_cell_id(&sdt.blocks, cell_id) {
                    return Some(paragraph);
                }
            }
            _ => {}
        }
    }
    None
}

fn table_column_count(table: &Table) -> usize {
    if !table.grid.is_empty() {
        return table.grid.len();
    }
    table
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| cell.properties.grid_span.unwrap_or(1).max(1) as usize)
                .sum()
        })
        .max()
        .unwrap_or(0)
}

fn active_column_width(table: &Table, column: usize) -> Option<i32> {
    table
        .grid
        .get(column)
        .and_then(|col| col.width_twips)
        .or_else(|| {
            let grid = TableGridMap::build(table);
            (0..grid.row_count()).find_map(|r| {
                let slot = grid.cell_at(r, column).filter(|slot| slot.span == 1)?;
                table.rows[r].cells[slot.cell]
                    .properties
                    .width
                    .and_then(|width| width.dxa_twips())
            })
        })
}

fn set_grid_column_width(table: &mut Table, column: usize, width: Option<i32>) {
    let columns = TableGridMap::build(table).column_count();
    if table.grid.len() < columns {
        table.grid.resize(columns, GridColumn { width_twips: None });
    }
    if let Some(grid_col) = table.grid.get_mut(column) {
        grid_col.width_twips = width;
    }
    crate::docs::edit::table_structure::sync_cell_widths(table);
    if width.is_none() {
        let grid = TableGridMap::build(table);
        for r in 0..grid.row_count() {
            if let Some(slot) = grid.cell_at(r, column) {
                table.rows[r].cells[slot.cell].properties.width = None;
            }
        }
    }
}

fn grid_column_of(table: &Table, row: usize, cell_index: usize) -> usize {
    TableGridMap::build(table)
        .cell(row, cell_index)
        .map_or(cell_index, |slot| slot.first_column)
}

fn height_rule_name(rule: HeightRule) -> String {
    match rule {
        HeightRule::Auto => "auto",
        HeightRule::AtLeast => "atLeast",
        HeightRule::Exact => "exact",
    }
    .to_owned()
}

fn uniform_margins(margins: CellMargins) -> Option<i32> {
    let top = margins.top_twips?;
    (margins.start_twips == Some(top)
        && margins.bottom_twips == Some(top)
        && margins.end_twips == Some(top))
    .then_some(top)
}

fn ensure_optional_twips(label: &str, value: i32) -> Result<(), JsValue> {
    if (-1..=31_680).contains(&value) {
        Ok(())
    } else {
        Err(to_js(format!(
            "{label} must be -1 or between 0 and 31680 twips"
        )))
    }
}

fn ensure_signed_twips(label: &str, value: i32) -> Result<(), JsValue> {
    if (-31_680..=31_680).contains(&value) {
        Ok(())
    } else {
        Err(to_js(format!(
            "{label} must be between -31680 and 31680 twips"
        )))
    }
}

fn required_twips(label: &str, value: i32) -> Result<i32, JsValue> {
    if (0..=31_680).contains(&value) {
        Ok(value)
    } else {
        Err(to_js(format!("{label} must be between 0 and 31680 twips")))
    }
}

fn normalize_table_metadata(label: &str, value: String) -> Result<Option<String>, JsValue> {
    let value = value.trim().to_owned();
    if value.len() > 255 {
        return Err(to_js(format!("{label} must be at most 255 bytes")));
    }
    Ok((!value.is_empty()).then_some(value))
}

fn distribute_twips(total: i64, parts: usize) -> Result<Vec<i32>, JsValue> {
    if parts == 0 || total < parts as i64 || total > i64::from(i32::MAX) {
        return Err(to_js(
            "table dimensions are outside the supported range".into(),
        ));
    }
    let base = total / parts as i64;
    let remainder = (total % parts as i64) as usize;
    (0..parts)
        .map(|index| {
            i32::try_from(base + i64::from((index < remainder) as u8))
                .map_err(|_| to_js("table dimensions are outside the supported range".into()))
        })
        .collect()
}

const MIN_COLUMN_TWIPS: i32 = 72;

#[derive(serde::Serialize)]
struct ChromeJson {
    tables: Vec<ChromeTableJson>,
}

#[derive(serde::Serialize)]
struct ChromeTableJson {
    node: String,
    regular: bool,
    #[serde(rename = "draggableColumns")]
    draggable_columns: Vec<u32>,
    rows: u32,
    columns: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    #[serde(rename = "clearAbove")]
    clear_above: i32,
    #[serde(rename = "clearBefore")]
    clear_before: i32,
    #[serde(rename = "colEdges")]
    col_edges: Vec<ChromeEdgeJson>,
    #[serde(rename = "rowEdges")]
    row_edges: Vec<ChromeEdgeJson>,
}

#[derive(serde::Serialize)]
struct ChromeEdgeJson {
    i: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    width: i32,
    height: i32,
    outer: bool,
    anchor: String,
}

fn ordered_move_indices(
    axis: &str,
    from: u32,
    to: u32,
    count: usize,
) -> Result<(usize, usize), String> {
    let (from, to) = (from as usize, to as usize);
    if from >= count || to >= count {
        return Err(format!("{axis} is outside the table"));
    }
    if from == to {
        return Err(format!("{axis} is already at that position"));
    }
    Ok((from, to))
}

fn table_is_regular(table: &Table) -> bool {
    TableGridMap::build(table).is_regular()
}

fn draggable_column_boundaries(table: &Table) -> Vec<u32> {
    let columns = TableGridMap::build(table).column_count();
    (0..columns as u32).collect()
}

fn table_selection_anchors(
    table: &Table,
    row_index: usize,
    col_index: usize,
    mode: &str,
) -> Vec<NodeId> {
    let grid = TableGridMap::build(table);
    let regions = match (mode, grid.region_of(row_index, col_index)) {
        ("row", Some(_)) => grid.regions_in_rows(row_index, row_index),
        ("column", Some(region)) => {
            grid.regions_in_columns(region.first_column, region.last_column)
        }
        ("table", _) => (0..grid.regions().len()).collect(),
        _ => Vec::new(),
    };
    regions
        .into_iter()
        .filter_map(|index| {
            let region = grid.region(index);
            table.rows[region.first_row]
                .cells
                .get(region.anchor_cell)
                .and_then(first_paragraph_of_cell)
        })
        .collect()
}

fn nth_cell_plain_text(row: &TableRow, col: usize) -> Result<String, String> {
    if row.cells.is_empty() {
        return Err("row has no cells".to_owned());
    }
    let index = col.min(row.cells.len() - 1);
    let cell = &row.cells[index];
    let paragraph = cell
        .blocks
        .first()
        .and_then(|block| match block {
            BlockNode::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        })
        .ok_or_else(|| {
            refused!(
            "table.sort-non-text-cell",
            "Every cell in the column being sorted has to hold plain paragraph text, and one of \
             them does not."
        ).to_owned()
        })?;
    Ok(node_plain_text(&paragraph.inlines))
}

fn parse_table_formula(formula: &str) -> Result<(String, String), JsValue> {
    let formula = formula.trim().to_ascii_uppercase();
    let (operation, rest) = formula.split_once('(').ok_or_else(|| {
        to_js(
            refused!(
                "table.formula-malformed",
                "A table formula looks like =SUM(ABOVE)."
            )
            .into(),
        )
    })?;
    let range = rest.strip_suffix(')').ok_or_else(|| {
        to_js(
            refused!(
                "table.formula-unclosed",
                "This formula is missing its closing bracket."
            )
            .into(),
        )
    })?;
    let operation = operation.strip_prefix('=').unwrap_or(operation);
    if !matches!(operation, "SUM" | "AVERAGE" | "MIN" | "MAX") || !matches!(range, "ABOVE" | "LEFT")
    {
        return Err(to_js(
            "supported formulas are SUM, AVERAGE, MIN, or MAX over ABOVE or LEFT".into(),
        ));
    }
    let original = formula;
    let (operation, rest) = original.split_once('(').unwrap();
    Ok((
        operation.strip_prefix('=').unwrap_or(operation).to_owned(),
        rest.strip_suffix(')').unwrap().to_owned(),
    ))
}

fn formula_values(
    table: &Table,
    row: usize,
    column: usize,
    range: &str,
) -> Result<Vec<f64>, JsValue> {
    let mut values = Vec::new();
    let cells = match range {
        "ABOVE" => table.rows[..row]
            .iter()
            .map(|r| &r.cells[column])
            .collect::<Vec<_>>(),
        "LEFT" => table.rows[row].cells[..column].iter().collect::<Vec<_>>(),
        _ => {
            return Err(to_js(
                refused!(
                    "table.formula-unsupported-range",
                    "That formula range is not supported; use ABOVE, BELOW, LEFT or RIGHT."
                )
                .into(),
            ));
        }
    };
    for cell in cells {
        let text = cell
            .blocks
            .first()
            .and_then(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(node_plain_text(&paragraph.inlines)),
                _ => None,
            })
            .ok_or_else(|| {
                to_js(refused!(
                "table.formula-non-text-cell",
                "One of the cells this formula covers holds something other than paragraph text."
            ).into())
            })?;
        if let Ok(value) = text.trim().parse::<f64>() {
            values.push(value);
        }
    }
    Ok(values)
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}")
    }
}

fn split_table_cell(
    mut table: Table,
    row_index: usize,
    col_index: usize,
    ids: &mut IdGenerator,
) -> Result<Table, String> {
    let row = table
        .rows
        .get(row_index)
        .ok_or_else(|| "cell row is outside the table".to_owned())?;
    let cell = row
        .cells
        .get(col_index)
        .ok_or_else(|| "cell column is outside the table".to_owned())?;
    if matches!(
        cell.properties.vertical_merge,
        Some(VerticalMerge::Continue)
    ) {
        return Err(refused!(
            "table.unmerge-not-anchor",
            "Unmerge from the top-left cell of the merged area."
        )
        .into());
    }
    let width = cell.properties.grid_span.unwrap_or(1).max(1) as usize;
    let mut height = 1usize;
    if matches!(cell.properties.vertical_merge, Some(VerticalMerge::Restart)) {
        for row in table.rows.iter().skip(row_index + 1) {
            let Some(next) = row.cells.get(col_index) else {
                break;
            };
            if next.properties.vertical_merge == Some(VerticalMerge::Continue)
                && next.properties.grid_span.unwrap_or(1).max(1) as usize == width
            {
                height += 1;
            } else {
                break;
            }
        }
    }
    if width == 1 && height == 1 {
        return Err(refused!(
            "table.unmerge-not-merged",
            "This cell is not merged, so there is nothing to unmerge."
        )
        .into());
    }

    for r in row_index..row_index + height {
        let row = table
            .rows
            .get_mut(r)
            .ok_or_else(|| "merged row is outside the table".to_owned())?;
        let cell = row
            .cells
            .get_mut(col_index)
            .ok_or_else(|| "merged cell is outside the row".to_owned())?;
        cell.properties.grid_span = None;
        cell.properties.vertical_merge = None;
        if r != row_index {
            cell.blocks = vec![empty_paragraph_block(ids)?];
        }
        for offset in 1..width {
            row.cells
                .insert(col_index + offset, empty_table_cell(ids, None)?);
        }
    }
    Ok(table)
}

fn split_table_cell_counts(
    table: Table,
    row_index: usize,
    col_index: usize,
    requested_rows: usize,
    requested_columns: usize,
    ids: &mut IdGenerator,
) -> Result<Table, String> {
    if requested_rows == 0 && requested_columns == 0 {
        return split_table_cell(table, row_index, col_index, ids);
    }
    let mut table = table;
    let rows = requested_rows.max(1);
    let columns = requested_columns.max(1);
    if rows == 1 && columns == 1 {
        return Err(refused!(
            "table.split-needs-more-than-one",
            "Choose more than one row or more than one column to split this cell."
        )
        .into());
    }
    if rows > 20 || columns > 20 {
        return Err(refused!(
            "table.split-count-out-of-range",
            "Split counts have to be between 1 and 20."
        )
        .into());
    }
    let target_row = table
        .rows
        .get(row_index)
        .ok_or_else(|| "cell row is outside the table".to_owned())?;
    let target = target_row
        .cells
        .get(col_index)
        .ok_or_else(|| "cell column is outside the table".to_owned())?;
    if target.properties.vertical_merge.is_some() {
        return Err(refused!(
            "table.split-vertically-merged",
            "A cell merged down the rows cannot be split into a grid yet. Unmerge it first."
        )
        .into());
    }
    let width = target.properties.grid_span.unwrap_or(1).max(1) as usize;
    if columns < width {
        return Err(refused!(
            "table.split-too-few-columns",
            "Split into at least as many columns as this cell already spans."
        )
        .into());
    }
    let g0 = cell_grid_start(target_row, col_index);
    if table.grid.len() < g0 + width {
        return Err(refused!(
            "table.split-past-grid",
            "This cell reaches past the end of the table grid, so it cannot be split."
        )
        .into());
    }
    split_cell_columns_phase(&mut table, row_index, col_index, g0, width, columns, ids)?;
    if rows > 1 {
        split_cell_rows_phase(&mut table, row_index, col_index, columns, rows, ids)?;
    }
    Ok(table)
}

fn split_cell_columns_phase(
    table: &mut Table,
    row_index: usize,
    col_index: usize,
    g0: usize,
    width: usize,
    columns: usize,
    ids: &mut IdGenerator,
) -> Result<(), String> {
    let footprint_end = g0 + width;
    let grid_total = table.grid[g0..footprint_end]
        .iter()
        .map(|column| column.width_twips.unwrap_or(1))
        .sum::<i32>();
    let widths = distribute_twips(i64::from(grid_total), columns).map_err(|_| {
        refused!(
            "table.split-too-narrow",
            "This cell is too narrow to split into that many columns."
        )
        .to_owned()
    })?;
    table.grid.splice(
        g0..footprint_end,
        widths.iter().map(|width| GridColumn {
            width_twips: Some(*width),
        }),
    );
    let delta = columns as isize - width as isize;
    for (ri, row) in table.rows.iter_mut().enumerate() {
        let mut ranges = Vec::with_capacity(row.cells.len());
        let mut start = 0usize;
        for cell in &row.cells {
            let span = cell.properties.grid_span.unwrap_or(1).max(1) as usize;
            ranges.push((start, start + span));
            start += span;
        }
        let overlapping: Vec<usize> = ranges
            .iter()
            .enumerate()
            .filter(|(_, (a, b))| *a < footprint_end && *b > g0)
            .map(|(ci, _)| ci)
            .collect();
        let Some(&first_ci) = overlapping.first() else {
            return Err(refused!(
                "table.split-row-too-short",
                "A row of this table does not reach the column being split."
            )
            .into());
        };
        let &last_ci = overlapping.last().expect("non-empty overlap");
        let (first_a, _) = ranges[first_ci];
        let (_, last_b) = ranges[last_ci];
        if overlapping.len() == 1 && first_a <= g0 && last_b >= footprint_end {
            if ri == row_index && first_ci == col_index {
                let mut anchor = row.cells.remove(first_ci);
                anchor.properties.grid_span = None;
                anchor.properties.width = Some(TableWidth::dxa(widths[0]));
                let mut cells = Vec::with_capacity(columns);
                cells.push(anchor);
                for width in widths.iter().skip(1) {
                    cells.push(empty_table_cell(ids, Some(*width))?);
                }
                row.cells.splice(first_ci..first_ci, cells);
            } else {
                let span = (last_b - first_a) as isize + delta;
                row.cells[first_ci].properties.grid_span = (span > 1).then_some(span as u32);
            }
        } else {
            if first_a != g0 || last_b != footprint_end {
                return Err(refused!(
                    "table.split-unaligned",
                    "The cells around this one do not line up with its edges, so the split would \
                     be ambiguous. Unmerge the neighbouring cells first."
                )
                .into());
            }
            let existing = overlapping.len();
            if columns < existing {
                return Err(refused!(
                    "table.split-fewer-than-spanned",
                    "This cell cannot be split into fewer columns than the row below it already \
                     uses."
                )
                .into());
            }
            for (offset, &ci) in overlapping.iter().enumerate() {
                row.cells[ci].properties.grid_span = None;
                row.cells[ci].properties.width = Some(TableWidth::dxa(widths[offset]));
            }
            let mut extra = Vec::with_capacity(columns - existing);
            for width in &widths[existing..columns] {
                extra.push(empty_table_cell(ids, Some(*width))?);
            }
            row.cells.splice(last_ci + 1..last_ci + 1, extra);
        }
    }
    Ok(())
}

fn split_cell_rows_phase(
    table: &mut Table,
    row_index: usize,
    col_index: usize,
    columns: usize,
    rows: usize,
    ids: &mut IdGenerator,
) -> Result<(), String> {
    let footprint = col_index..col_index + columns;
    let template: Vec<(bool, Option<u32>, Option<i32>)> = {
        let target_row = table
            .rows
            .get_mut(row_index)
            .ok_or_else(|| "cell row is outside the table".to_owned())?;
        target_row
            .cells
            .iter_mut()
            .enumerate()
            .map(|(ci, cell)| {
                let inside = footprint.contains(&ci);
                if !inside && cell.properties.vertical_merge.is_none() {
                    cell.properties.vertical_merge = Some(VerticalMerge::Restart);
                }
                (
                    inside,
                    cell.properties.grid_span,
                    cell.properties.width.and_then(|w| w.dxa_twips()),
                )
            })
            .collect()
    };
    let mut new_rows = Vec::with_capacity(rows - 1);
    for _ in 1..rows {
        let mut cells = Vec::with_capacity(template.len());
        for &(inside, span, width) in &template {
            if inside {
                cells.push(empty_table_cell(ids, width)?);
            } else {
                let cell_id = ids.next_id().map_err(|_| "id space exhausted".to_owned())?;
                cells.push(TableCell {
                    id: cell_id,
                    properties: TableCellProperties {
                        grid_span: span,
                        vertical_merge: Some(VerticalMerge::Continue),
                        width: width.map(TableWidth::dxa),
                        ..TableCellProperties::default()
                    },
                    blocks: vec![empty_paragraph_block(ids)?],
                });
            }
        }
        let row_id = ids.next_id().map_err(|_| "id space exhausted".to_owned())?;
        new_rows.push(TableRow {
            id: row_id,
            properties: Default::default(),
            cells,
        });
    }
    let at = row_index + 1;
    table.rows.splice(at..at, new_rows);
    Ok(())
}

fn empty_table_cell(ids: &mut IdGenerator, width_twips: Option<i32>) -> Result<TableCell, String> {
    let cell_id = ids.next_id().map_err(|_| "id space exhausted".to_owned())?;
    Ok(TableCell {
        id: cell_id,
        properties: TableCellProperties {
            width: width_twips.map(TableWidth::dxa),
            ..TableCellProperties::default()
        },
        blocks: vec![empty_paragraph_block(ids)?],
    })
}

fn empty_paragraph_block(ids: &mut IdGenerator) -> Result<BlockNode, String> {
    let para_id = ids.next_id().map_err(|_| "id space exhausted".to_owned())?;
    Ok(BlockNode::Paragraph(Paragraph {
        id: para_id,
        properties: ParagraphProperties::default().into(),
        inlines: Vec::new(),
    }))
}

const CHECKBOX_UNCHECKED: &str = "\u{2610}";
const CHECKBOX_CHECKED_TICK: &str = "\u{2611}";
const CHECKBOX_CHECKED_CROSS: &str = "\u{2612}";

fn checklist_level(checked: bool, level: u8) -> NumberingLevel {
    let glyph = if checked {
        CHECKBOX_CHECKED_CROSS
    } else {
        CHECKBOX_UNCHECKED
    };
    NumberingLevel {
        picture_bullet: None,
        num_fmt: Some(NumberFormat::Bullet),
        lvl_text: Some(glyph.to_string()),
        ..crate::docs::command::lists::level(false, level)
    }
}

const fn protection_token(edit: DocumentProtectionEdit) -> &'static str {
    match edit {
        DocumentProtectionEdit::None => "none",
        DocumentProtectionEdit::ReadOnly => "readOnly",
        DocumentProtectionEdit::Comments => "comments",
        DocumentProtectionEdit::TrackedChanges => "trackedChanges",
        DocumentProtectionEdit::Forms => "forms",
    }
}

fn protection_edit(token: &str) -> Option<DocumentProtectionEdit> {
    Some(match token {
        "none" => DocumentProtectionEdit::None,
        "readOnly" => DocumentProtectionEdit::ReadOnly,
        "comments" => DocumentProtectionEdit::Comments,
        "trackedChanges" => DocumentProtectionEdit::TrackedChanges,
        "forms" => DocumentProtectionEdit::Forms,
        _ => return None,
    })
}

fn number_format_token(format: &NumberFormat) -> &str {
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

fn number_format_from_token(token: &str) -> Option<NumberFormat> {
    Some(match token {
        "decimal" => NumberFormat::Decimal,
        "decimalZero" => NumberFormat::DecimalZero,
        "lowerLetter" => NumberFormat::LowerLetter,
        "upperLetter" => NumberFormat::UpperLetter,
        "lowerRoman" => NumberFormat::LowerRoman,
        "upperRoman" => NumberFormat::UpperRoman,
        _ => return None,
    })
}

fn apply_marker_spec(level: &mut NumberingLevel, spec: &str) -> Result<(), String> {
    level.picture_bullet = None;
    if let Some(glyph) = spec.strip_prefix("bullet:") {
        if glyph.is_empty() {
            return Err(
                refused!("list.bullet-glyph-required", "Choose a bullet character.").into(),
            );
        }
        level.num_fmt = Some(NumberFormat::Bullet);
        level.lvl_text = Some(glyph.to_string());
        return Ok(());
    }
    let format =
        number_format_from_token(spec).ok_or_else(|| format!("unsupported list format: {spec}"))?;
    level.num_fmt = Some(format);
    let has_placeholder = level.lvl_text.as_deref().is_some_and(|t| t.contains('%'));
    if !has_placeholder {
        let placeholders = (1..=u16::from(level.level) + 1)
            .map(|part| format!("%{part}"))
            .collect::<Vec<_>>()
            .join(".");
        level.lvl_text = Some(format!("{placeholders}."));
    }
    Ok(())
}

fn history_span(forward: &[&Operation], undo: bool) -> Option<(Pos, Pos)> {
    fn union(ranges: &[EditRange]) -> Option<(Pos, Pos)> {
        let first = ranges.first()?;
        let last = ranges.last()?;
        if ranges
            .iter()
            .all(|range| range.start.node == first.start.node)
        {
            let start = ranges.iter().map(|range| range.start.offset).min()?;
            let end = ranges.iter().map(|range| range.end.offset).max()?;
            return Some((
                Pos::new(first.start.node, start),
                Pos::new(first.start.node, end),
            ));
        }
        Some((first.start, last.end))
    }
    let formatted: Option<Vec<EditRange>> = forward
        .iter()
        .map(|op| match op {
            Operation::FormatText { range, .. }
            | Operation::ClearFormatting { range }
            | Operation::SetHyperlink { range, .. } => Some(*range),
            _ => None,
        })
        .collect();
    if let Some(ranges) = formatted.filter(|ranges| !ranges.is_empty()) {
        return union(&ranges).filter(|(start, end)| start != end);
    }
    if !undo {
        return None;
    }
    let deleted: Vec<EditRange> = forward
        .iter()
        .filter_map(|op| match op {
            Operation::DeleteText { range } => Some(*range),
            _ => None,
        })
        .collect();
    if !deleted.is_empty() {
        return union(&deleted);
    }
    match forward.first()? {
        Operation::InsertText { at, .. }
        | Operation::InsertInlineObject { at, .. }
        | Operation::SplitParagraph { at, .. } => Some((*at, *at)),
        _ => None,
    }
}

fn caret_after(op: &Operation, inverse: Option<&Operation>, document: &Document) -> Pos {
    let doc_id = document.id();
    let table_anchor = |table| {
        find_table(document, table)
            .and_then(|table| table.rows.first())
            .and_then(first_paragraph_of_row)
            .map_or_else(|| Pos::new(table, 0), |paragraph| Pos::new(paragraph, 0))
    };
    match op {
        Operation::InsertText { at, text } => Pos::new(at.node, at.offset + text.len() as u32),
        Operation::DeleteText { range } => range.start,
        Operation::SplitParagraph { new_id, .. } => Pos::new(*new_id, 0),
        Operation::JoinParagraphs { first, .. } => match inverse {
            Some(Operation::SplitParagraph { at, .. }) => *at,
            _ => Pos::new(*first, 0),
        },
        Operation::FormatText { range, .. } | Operation::ClearFormatting { range } => range.start,
        Operation::SetHyperlink { range, .. } => range.start,
        Operation::SetInlines { node, .. } | Operation::SetParagraphProperties { node, .. } => {
            Pos::new(*node, 0)
        }
        Operation::InsertRow { table, row, .. } => {
            first_paragraph_of_row(row).map_or_else(|| Pos::new(*table, 0), |p| Pos::new(p, 0))
        }
        Operation::DeleteRow { table, .. } => table_anchor(*table),
        Operation::InsertColumn { table, cells, .. } => cells
            .first()
            .and_then(first_paragraph_of_cell)
            .map_or_else(|| Pos::new(*table, 0), |p| Pos::new(p, 0)),
        Operation::DeleteColumn { table, .. } => table_anchor(*table),
        Operation::DeleteTable { table } => Pos::new(*table, 0),
        Operation::InsertTable { table, .. } => table
            .rows
            .first()
            .and_then(first_paragraph_of_row)
            .map_or_else(|| Pos::new(table.id, 0), |p| Pos::new(p, 0)),
        Operation::InsertBlocks { blocks, .. } => blocks
            .first()
            .map(first_pos_of_block)
            .unwrap_or_else(|| Pos::new(doc_id, 0)),
        Operation::DeleteBlocks { container, .. } => Pos::new(container.unwrap_or(doc_id), 0),
        Operation::SetExtent { object, .. }
        | Operation::SetGroupGeometry { object, .. }
        | Operation::SetAnchor { object, .. }
        | Operation::SetImageCrop { object, .. }
        | Operation::SetObjectDescr { object, .. }
        | Operation::SetObjectLocks { object, .. } => Pos::new(*object, 0),
        Operation::DeleteObject { object } => Pos::new(*object, 0),
        Operation::InsertObjectNode { owner, .. } => Pos::new(*owner, 0),
        Operation::InsertInlineObject { at, node } => Pos::new(
            at.node,
            at.offset
                .saturating_add(crate::docs::edit::inline_text_len(node)),
        ),
        Operation::RemoveInlineObject { object } => Pos::new(*object, 0),
        Operation::SetTableCellProperties { cell, .. } => {
            first_paragraph_of_cell_id(document.body(), *cell)
                .map_or_else(|| Pos::new(*cell, 0), |paragraph| Pos::new(paragraph, 0))
        }
        Operation::SetTableProperties { table, .. } | Operation::ReplaceTable { table, .. } => {
            table_anchor(*table)
        }
        Operation::SetCoreProperties { .. } => Pos::new(doc_id, 0),
        Operation::UpdateReviewState { .. } => Pos::new(doc_id, 0),
        Operation::SetDocumentProtection { .. }
        | Operation::SetDefaultTabStop { .. }
        | Operation::RestoreDefaultTabStop { .. }
        | Operation::SetDocumentBackground { .. }
        | Operation::SetMirroredMargins { .. } => Pos::new(doc_id, 0),
        Operation::SetSectionGeometry { .. } => Pos::new(doc_id, 0),
        Operation::SetSectionLineNumbering { .. }
        | Operation::SetSectionPageBorders { .. }
        | Operation::SetNoteProperties { .. }
        | Operation::SetSectionPageNumbering { .. }
        | Operation::SetSectionVerticalAlignment { .. }
        | Operation::SetSectionWatermark { .. } => Pos::new(doc_id, 0),
        Operation::SpliceSectionBoundary { .. } => Pos::new(doc_id, 0),
        Operation::SetStyleDefinition { .. }
        | Operation::SetAbstractNumbering { .. }
        | Operation::SetNumberingInstance { .. }
        | Operation::SetMediaReference { .. } => Pos::new(doc_id, 0),
        Operation::CreateBookmark { start, .. } => *start,
        Operation::DeleteBookmark { .. } | Operation::RenameBookmark { .. } => Pos::new(doc_id, 0),
        Operation::InsertField { at, field } => Pos::new(
            at.node,
            at.offset.saturating_add(
                crate::docs::layout::flow::node_plain_text(&field.inlines).len() as u32,
            ),
        ),
        Operation::RemoveField { .. } => match inverse {
            Some(Operation::InsertField { at, .. }) => *at,
            _ => Pos::new(doc_id, 0),
        },
        Operation::InsertFieldRange { blocks, .. } => blocks
            .iter()
            .find_map(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(Pos::new(paragraph.id, 0)),
                _ => None,
            })
            .unwrap_or_else(|| Pos::new(doc_id, 0)),
        Operation::RemoveFieldRange { .. } => Pos::new(doc_id, 0),
        Operation::InsertNote { blocks, .. } => blocks
            .first()
            .map_or_else(|| Pos::new(doc_id, 0), first_pos_of_block),
        Operation::RemoveNote { .. } => Pos::new(doc_id, 0),
        Operation::CreateHeaderFooterBody { .. }
        | Operation::RemoveHeaderFooterBody { .. }
        | Operation::SetSectionRunningRef { .. }
        | Operation::SetSectionTitlePage { .. }
        | Operation::SetEvenAndOddHeaders { .. }
        | Operation::SetTrackRevisions { .. }
        | Operation::SetSectionFormProtection { .. }
        | Operation::SetShapeFill { .. }
        | Operation::SetShapeStroke { .. }
        | Operation::SetTextBoxBody { .. }
        | Operation::SetChartDefinition { .. } => Pos::new(doc_id, 0),
    }
}

fn prev_char_boundary(text: &str, offset: usize) -> usize {
    let mut i = offset.min(text.len()).saturating_sub(1);
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char_boundary(text: &str, offset: usize) -> usize {
    let mut i = (offset + 1).min(text.len());
    while i < text.len() && !text.is_char_boundary(i) {
        i += 1;
    }
    i
}

#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct EditResult {
    node: String,
    offset: u32,
    revision: u32,
    page_count: u32,
    dirty: Vec<u32>,
    paste_loss: Vec<String>,
    placed_object: String,
    anchor: Option<Pos>,
}

impl EditResult {
    fn select(&mut self, span: Option<(Pos, Pos)>) {
        if let Some((anchor, focus)) = span {
            self.node = focus.node.to_string();
            self.offset = focus.offset;
            self.anchor = (anchor != focus).then_some(anchor);
        }
    }
}

#[wasm_bindgen]
impl EditResult {
    #[wasm_bindgen(getter, js_name = anchorNode)]
    #[must_use]
    pub fn anchor_node(&self) -> String {
        self.anchor
            .map_or_else(|| self.node.clone(), |anchor| anchor.node.to_string())
    }

    #[wasm_bindgen(getter, js_name = anchorOffset)]
    #[must_use]
    pub fn anchor_offset(&self) -> u32 {
        self.anchor.map_or(self.offset, |anchor| anchor.offset)
    }

    #[wasm_bindgen(getter, js_name = placedObject)]
    #[must_use]
    pub fn placed_object(&self) -> String {
        self.placed_object.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn node(&self) -> String {
        self.node.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn offset(&self) -> u32 {
        self.offset
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn revision(&self) -> u32 {
        self.revision
    }

    #[wasm_bindgen(getter, js_name = pageCount)]
    #[must_use]
    pub fn page_count(&self) -> u32 {
        self.page_count
    }

    #[wasm_bindgen(getter, js_name = dirtyPages)]
    #[must_use]
    pub fn dirty_pages(&self) -> Vec<u32> {
        self.dirty.clone()
    }

    #[wasm_bindgen(getter, js_name = pasteLoss)]
    #[must_use]
    pub fn paste_loss(&self) -> Vec<String> {
        self.paste_loss.clone()
    }
}

#[wasm_bindgen]
#[derive(Clone, Copy, Debug, Default)]
pub struct Format {
    bold_state: u8,
    italic_state: u8,
    underline_state: u8,
    strike_state: u8,
}

#[wasm_bindgen]
impl Format {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn bold(&self) -> bool {
        self.bold_state == 1
    }

    #[wasm_bindgen(getter, js_name = boldState)]
    #[must_use]
    pub fn bold_state(&self) -> u8 {
        self.bold_state
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn italic(&self) -> bool {
        self.italic_state == 1
    }

    #[wasm_bindgen(getter, js_name = italicState)]
    #[must_use]
    pub fn italic_state(&self) -> u8 {
        self.italic_state
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn underline(&self) -> bool {
        self.underline_state == 1
    }

    #[wasm_bindgen(getter, js_name = underlineState)]
    #[must_use]
    pub fn underline_state(&self) -> u8 {
        self.underline_state
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn strike(&self) -> bool {
        self.strike_state == 1
    }

    #[wasm_bindgen(getter, js_name = strikeState)]
    #[must_use]
    pub fn strike_state(&self) -> u8 {
        self.strike_state
    }
}

#[wasm_bindgen]
#[derive(Clone, Copy, Debug, Default)]
pub struct RulerGeometry {
    width_twip: i32,
    margin_start_twip: i32,
    margin_end_twip: i32,
}

#[wasm_bindgen]
impl RulerGeometry {
    #[wasm_bindgen(getter, js_name = widthTwip)]
    #[must_use]
    pub fn width_twip(&self) -> i32 {
        self.width_twip
    }

    #[wasm_bindgen(getter, js_name = marginStartTwip)]
    #[must_use]
    pub fn margin_start_twip(&self) -> i32 {
        self.margin_start_twip
    }

    #[wasm_bindgen(getter, js_name = marginEndTwip)]
    #[must_use]
    pub fn margin_end_twip(&self) -> i32 {
        self.margin_end_twip
    }
}

#[wasm_bindgen]
#[derive(Clone, Copy, Debug, Default)]
pub struct Indents {
    start_twip: i32,
    end_twip: i32,
    first_line_twip: i32,
    hanging_twip: i32,
}

#[wasm_bindgen]
impl Indents {
    #[wasm_bindgen(getter, js_name = startTwip)]
    #[must_use]
    pub fn start_twip(&self) -> i32 {
        self.start_twip
    }

    #[wasm_bindgen(getter, js_name = endTwip)]
    #[must_use]
    pub fn end_twip(&self) -> i32 {
        self.end_twip
    }

    #[wasm_bindgen(getter, js_name = firstLineTwip)]
    #[must_use]
    pub fn first_line_twip(&self) -> i32 {
        self.first_line_twip
    }

    #[wasm_bindgen(getter, js_name = hangingTwip)]
    #[must_use]
    pub fn hanging_twip(&self) -> i32 {
        self.hanging_twip
    }
}

#[wasm_bindgen]
#[derive(Clone, Copy, Debug)]
pub struct ParagraphSpacing {
    before_twip: i32,
    after_twip: i32,
    line_percent: u32,
    line_rule: u8,
    line_twip: i32,
    before_from_style: bool,
    after_from_style: bool,
    line_from_style: bool,
}

impl Default for ParagraphSpacing {
    fn default() -> Self {
        Self {
            before_twip: -1,
            after_twip: -1,
            line_percent: 0,
            line_rule: 0,
            line_twip: 0,
            before_from_style: false,
            after_from_style: false,
            line_from_style: false,
        }
    }
}

#[wasm_bindgen]
impl ParagraphSpacing {
    #[wasm_bindgen(getter, js_name = beforeTwip)]
    #[must_use]
    pub fn before_twip(&self) -> i32 {
        self.before_twip
    }

    #[wasm_bindgen(getter, js_name = afterTwip)]
    #[must_use]
    pub fn after_twip(&self) -> i32 {
        self.after_twip
    }

    #[wasm_bindgen(getter, js_name = linePercent)]
    #[must_use]
    pub fn line_percent(&self) -> u32 {
        self.line_percent
    }

    #[wasm_bindgen(getter, js_name = lineRule)]
    #[must_use]
    pub fn line_rule(&self) -> u8 {
        self.line_rule
    }

    #[wasm_bindgen(getter, js_name = lineTwip)]
    #[must_use]
    pub fn line_twip(&self) -> i32 {
        self.line_twip
    }

    #[wasm_bindgen(getter, js_name = beforeFromStyle)]
    #[must_use]
    pub fn before_from_style(&self) -> bool {
        self.before_from_style
    }

    #[wasm_bindgen(getter, js_name = afterFromStyle)]
    #[must_use]
    pub fn after_from_style(&self) -> bool {
        self.after_from_style
    }

    #[wasm_bindgen(getter, js_name = lineFromStyle)]
    #[must_use]
    pub fn line_from_style(&self) -> bool {
        self.line_from_style
    }
}

fn spacing_view(spacing: Option<Spacing>) -> ParagraphSpacing {
    match spacing {
        Some(s) => ParagraphSpacing {
            before_twip: s.before_twips.unwrap_or(-1),
            after_twip: s.after_twips.unwrap_or(-1),
            line_percent: s.line_percent.map_or(0, u32::from),
            line_rule: match s.line_rule {
                Some(crate::docs::model::v1::LineRule::AtLeast) => 1,
                Some(crate::docs::model::v1::LineRule::Exact) => 2,
                _ => 0,
            },
            line_twip: s.line_twips.unwrap_or(0),
            ..ParagraphSpacing::default()
        },
        None => ParagraphSpacing::default(),
    }
}

fn resolved_paragraph_spacing(
    direct: &ParagraphProperties,
    cascade: &StyleCascade<'_>,
) -> ParagraphSpacing {
    let effective = cascade.resolve_paragraph(direct).spacing;
    let mut view = spacing_view(effective);
    let own = direct.spacing;
    view.before_from_style = effective.and_then(|s| s.before_twips).is_some()
        && own.and_then(|s| s.before_twips).is_none();
    view.after_from_style = effective.and_then(|s| s.after_twips).is_some()
        && own.and_then(|s| s.after_twips).is_none();
    let line_set =
        |s: Option<Spacing>| s.is_some_and(|s| s.line_percent.is_some() || s.line_twips.is_some());
    view.line_from_style = line_set(effective) && !line_set(own);
    view
}

#[wasm_bindgen]
#[derive(Clone, Debug, Default)]
pub struct ParagraphState {
    count: u32,
    alignment: String,
    alignment_mixed: bool,
    style: String,
    style_mixed: bool,
    start_twip: i32,
    start_mixed: bool,
    end_twip: i32,
    end_mixed: bool,
    first_line_twip: i32,
    first_line_mixed: bool,
    hanging_twip: i32,
    hanging_mixed: bool,
    before_twip: i32,
    before_mixed: bool,
    after_twip: i32,
    after_mixed: bool,
    line_percent: u32,
    line_mixed: bool,
    keep_next: u8,
    keep_lines: u8,
    page_break_before: u8,
    shading: i32,
    shading_mixed: bool,
    border_edges: u8,
    borders_mixed: bool,
}

#[wasm_bindgen]
impl ParagraphState {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn count(&self) -> u32 {
        self.count
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn alignment(&self) -> String {
        self.alignment.clone()
    }

    #[wasm_bindgen(getter, js_name = alignmentMixed)]
    #[must_use]
    pub fn alignment_mixed(&self) -> bool {
        self.alignment_mixed
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn style(&self) -> String {
        self.style.clone()
    }

    #[wasm_bindgen(getter, js_name = styleMixed)]
    #[must_use]
    pub fn style_mixed(&self) -> bool {
        self.style_mixed
    }

    #[wasm_bindgen(getter, js_name = startTwip)]
    #[must_use]
    pub fn start_twip(&self) -> i32 {
        self.start_twip
    }

    #[wasm_bindgen(getter, js_name = startMixed)]
    #[must_use]
    pub fn start_mixed(&self) -> bool {
        self.start_mixed
    }

    #[wasm_bindgen(getter, js_name = endTwip)]
    #[must_use]
    pub fn end_twip(&self) -> i32 {
        self.end_twip
    }

    #[wasm_bindgen(getter, js_name = endMixed)]
    #[must_use]
    pub fn end_mixed(&self) -> bool {
        self.end_mixed
    }

    #[wasm_bindgen(getter, js_name = firstLineTwip)]
    #[must_use]
    pub fn first_line_twip(&self) -> i32 {
        self.first_line_twip
    }

    #[wasm_bindgen(getter, js_name = firstLineMixed)]
    #[must_use]
    pub fn first_line_mixed(&self) -> bool {
        self.first_line_mixed
    }

    #[wasm_bindgen(getter, js_name = hangingTwip)]
    #[must_use]
    pub fn hanging_twip(&self) -> i32 {
        self.hanging_twip
    }

    #[wasm_bindgen(getter, js_name = hangingMixed)]
    #[must_use]
    pub fn hanging_mixed(&self) -> bool {
        self.hanging_mixed
    }

    #[wasm_bindgen(getter, js_name = beforeTwip)]
    #[must_use]
    pub fn before_twip(&self) -> i32 {
        self.before_twip
    }

    #[wasm_bindgen(getter, js_name = beforeMixed)]
    #[must_use]
    pub fn before_mixed(&self) -> bool {
        self.before_mixed
    }

    #[wasm_bindgen(getter, js_name = afterTwip)]
    #[must_use]
    pub fn after_twip(&self) -> i32 {
        self.after_twip
    }

    #[wasm_bindgen(getter, js_name = afterMixed)]
    #[must_use]
    pub fn after_mixed(&self) -> bool {
        self.after_mixed
    }

    #[wasm_bindgen(getter, js_name = linePercent)]
    #[must_use]
    pub fn line_percent(&self) -> u32 {
        self.line_percent
    }

    #[wasm_bindgen(getter, js_name = lineMixed)]
    #[must_use]
    pub fn line_mixed(&self) -> bool {
        self.line_mixed
    }

    #[wasm_bindgen(getter, js_name = keepNextState)]
    #[must_use]
    pub fn keep_next_state(&self) -> u8 {
        self.keep_next
    }

    #[wasm_bindgen(getter, js_name = keepLinesState)]
    #[must_use]
    pub fn keep_lines_state(&self) -> u8 {
        self.keep_lines
    }

    #[wasm_bindgen(getter, js_name = pageBreakBeforeState)]
    #[must_use]
    pub fn page_break_before_state(&self) -> u8 {
        self.page_break_before
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn shading(&self) -> i32 {
        self.shading
    }

    #[wasm_bindgen(getter, js_name = shadingMixed)]
    #[must_use]
    pub fn shading_mixed(&self) -> bool {
        self.shading_mixed
    }

    #[wasm_bindgen(getter, js_name = borderEdges)]
    #[must_use]
    pub fn border_edges(&self) -> u8 {
        self.border_edges
    }

    #[wasm_bindgen(getter, js_name = bordersMixed)]
    #[must_use]
    pub fn borders_mixed(&self) -> bool {
        self.borders_mixed
    }
}

#[wasm_bindgen]
#[derive(Clone, Copy, Debug, Default)]
pub struct ParagraphFlags {
    keep_next: bool,
    keep_lines: bool,
    page_break_before: bool,
}

#[wasm_bindgen]
impl ParagraphFlags {
    #[wasm_bindgen(getter, js_name = keepNext)]
    #[must_use]
    pub fn keep_next(&self) -> bool {
        self.keep_next
    }

    #[wasm_bindgen(getter, js_name = keepLines)]
    #[must_use]
    pub fn keep_lines(&self) -> bool {
        self.keep_lines
    }

    #[wasm_bindgen(getter, js_name = pageBreakBefore)]
    #[must_use]
    pub fn page_break_before(&self) -> bool {
        self.page_break_before
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct ParagraphCounts {
    words: u32,
    characters: u32,
    characters_with_spaces: u32,
}

impl ParagraphCounts {
    fn of(text: &str) -> Self {
        #[cfg(test)]
        PARAGRAPHS_COUNTED.with(|n| n.set(n.get() + 1));
        Self {
            words: text.split_whitespace().count() as u32,
            characters: text.chars().filter(|c| !c.is_whitespace()).count() as u32,
            characters_with_spaces: text.chars().count() as u32,
        }
    }
}

#[derive(Debug, Default)]
struct StatsLedger {
    at: Option<u32>,
    per_paragraph: HashMap<NodeId, ParagraphCounts>,
    stories: HashMap<NodeId, Vec<NodeId>>,
    totals: ParagraphCounts,
    paragraphs: u32,
    ambiguous: bool,
}

impl StatsLedger {
    fn rebuild(&mut self, document: &Document, revision: u32) {
        self.per_paragraph.clear();
        self.stories.clear();
        self.totals = ParagraphCounts::default();
        self.ambiguous = false;
        let mut paragraphs = 0_u32;
        visit_paragraphs_all_surfaces(document, &mut |paragraph| {
            let counts = ParagraphCounts::of(&node_plain_text(&paragraph.inlines));
            self.totals.words += counts.words;
            self.totals.characters += counts.characters;
            self.totals.characters_with_spaces += counts.characters_with_spaces;
            self.ambiguous |= self.per_paragraph.insert(paragraph.id, counts).is_some();
            let nested = story_paragraph_ids(paragraph);
            if !nested.is_empty() {
                self.stories.insert(paragraph.id, nested);
            }
            paragraphs += 1;
        });
        self.paragraphs = paragraphs;
        self.at = (!self.ambiguous).then_some(revision);
    }

    fn recount(&mut self, id: NodeId, new: ParagraphCounts) -> bool {
        let Some(old) = self.per_paragraph.get_mut(&id) else {
            return false;
        };
        self.totals.words = self.totals.words - old.words + new.words;
        self.totals.characters = self.totals.characters - old.characters + new.characters;
        self.totals.characters_with_spaces = self.totals.characters_with_spaces
            - old.characters_with_spaces
            + new.characters_with_spaces;
        *old = new;
        true
    }

    fn advance(&mut self, document: &Document, damage: &DirtySet, before: u32, after: u32) {
        if self.at != Some(before) || !damage.is_complete() {
            return;
        }
        self.at = None;
        for node in damage.iter() {
            let Some(paragraph) = document.paragraph(node) else {
                return;
            };
            let nested = story_paragraph_ids(paragraph);
            let known = self.stories.get(&node).map_or(&[][..], Vec::as_slice);
            if nested != known {
                return;
            }
            if !self.recount(
                node,
                ParagraphCounts::of(&node_plain_text(&paragraph.inlines)),
            ) {
                return;
            }
            let mut exact = true;
            if !nested.is_empty() {
                visit_text_box_paragraphs(&paragraph.inlines, &mut |story| {
                    exact &= self.recount(
                        story.id,
                        ParagraphCounts::of(&node_plain_text(&story.inlines)),
                    );
                });
            }
            if !exact {
                return;
            }
        }
        self.at = Some(after);
    }
}

fn story_paragraph_ids(paragraph: &Paragraph) -> Vec<NodeId> {
    let mut ids = Vec::new();
    visit_text_box_paragraphs(&paragraph.inlines, &mut |story| ids.push(story.id));
    ids
}

#[wasm_bindgen]
#[derive(Clone, Copy, Debug, Default)]
pub struct DocStats {
    words: u32,
    characters: u32,
    characters_with_spaces: u32,
    paragraphs: u32,
    pages: u32,
}

#[wasm_bindgen]
impl DocStats {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn words(&self) -> u32 {
        self.words
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn characters(&self) -> u32 {
        self.characters
    }

    #[wasm_bindgen(getter = charactersWithSpaces)]
    #[must_use]
    pub fn characters_with_spaces(&self) -> u32 {
        self.characters_with_spaces
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn paragraphs(&self) -> u32 {
        self.paragraphs
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn pages(&self) -> u32 {
        self.pages
    }
}

#[wasm_bindgen]
#[derive(Clone, Debug, Default)]
pub struct StylePreview {
    font_family: String,
    size_points: f32,
    bold: bool,
    italic: bool,
    underline: bool,
    color: String,
    alignment: String,
    spacing: ParagraphSpacing,
}

#[wasm_bindgen]
impl StylePreview {
    #[wasm_bindgen(getter, js_name = fontFamily)]
    #[must_use]
    pub fn font_family(&self) -> String {
        self.font_family.clone()
    }

    #[wasm_bindgen(getter, js_name = sizePoints)]
    #[must_use]
    pub fn size_points(&self) -> f32 {
        self.size_points
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn bold(&self) -> bool {
        self.bold
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn italic(&self) -> bool {
        self.italic
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn underline(&self) -> bool {
        self.underline
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn color(&self) -> String {
        self.color.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn alignment(&self) -> String {
        self.alignment.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn spacing(&self) -> ParagraphSpacing {
        self.spacing
    }
}

#[wasm_bindgen]
#[derive(Clone, Debug, Default)]
pub struct RunStyle {
    size_points: f32,
    size_mixed: bool,
    color: String,
    color_mixed: bool,
    font: String,
    font_mixed: bool,
    highlight: String,
    highlight_mixed: bool,
    underline_style: String,
    underline_style_mixed: bool,
    underline_color: String,
    underline_color_mixed: bool,
    superscript: bool,
    subscript: bool,
    vertical_align: String,
    vertical_align_mixed: bool,
}

#[wasm_bindgen]
impl RunStyle {
    #[wasm_bindgen(getter, js_name = sizePoints)]
    #[must_use]
    pub fn size_points(&self) -> f32 {
        self.size_points
    }

    #[wasm_bindgen(getter, js_name = sizeMixed)]
    #[must_use]
    pub fn size_mixed(&self) -> bool {
        self.size_mixed
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn color(&self) -> String {
        self.color.clone()
    }

    #[wasm_bindgen(getter, js_name = colorMixed)]
    #[must_use]
    pub fn color_mixed(&self) -> bool {
        self.color_mixed
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn font(&self) -> String {
        self.font.clone()
    }

    #[wasm_bindgen(getter, js_name = fontMixed)]
    #[must_use]
    pub fn font_mixed(&self) -> bool {
        self.font_mixed
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn highlight(&self) -> String {
        self.highlight.clone()
    }

    #[wasm_bindgen(getter, js_name = highlightMixed)]
    #[must_use]
    pub fn highlight_mixed(&self) -> bool {
        self.highlight_mixed
    }

    #[wasm_bindgen(getter, js_name = underlineStyle)]
    #[must_use]
    pub fn underline_style(&self) -> String {
        self.underline_style.clone()
    }

    #[wasm_bindgen(getter, js_name = underlineStyleMixed)]
    #[must_use]
    pub fn underline_style_mixed(&self) -> bool {
        self.underline_style_mixed
    }

    #[wasm_bindgen(getter, js_name = underlineColor)]
    #[must_use]
    pub fn underline_color(&self) -> String {
        self.underline_color.clone()
    }

    #[wasm_bindgen(getter, js_name = underlineColorMixed)]
    #[must_use]
    pub fn underline_color_mixed(&self) -> bool {
        self.underline_color_mixed
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn superscript(&self) -> bool {
        self.superscript
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn subscript(&self) -> bool {
        self.subscript
    }

    #[wasm_bindgen(getter, js_name = verticalAlign)]
    #[must_use]
    pub fn vertical_align(&self) -> String {
        self.vertical_align.clone()
    }

    #[wasm_bindgen(getter, js_name = verticalAlignMixed)]
    #[must_use]
    pub fn vertical_align_mixed(&self) -> bool {
        self.vertical_align_mixed
    }
}

#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct TextMatch {
    found: bool,
    start_node: String,
    start_offset: u32,
    end_node: String,
    end_offset: u32,
}

impl TextMatch {
    fn none() -> Self {
        Self {
            found: false,
            start_node: String::new(),
            start_offset: 0,
            end_node: String::new(),
            end_offset: 0,
        }
    }

    fn new(node: NodeId, start: usize, end: usize) -> Self {
        let node = node.to_string();
        Self {
            found: true,
            start_node: node.clone(),
            start_offset: start as u32,
            end_node: node,
            end_offset: end as u32,
        }
    }
}

#[wasm_bindgen]
impl TextMatch {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn found(&self) -> bool {
        self.found
    }

    #[wasm_bindgen(getter, js_name = startNode)]
    #[must_use]
    pub fn start_node(&self) -> String {
        self.start_node.clone()
    }

    #[wasm_bindgen(getter, js_name = startOffset)]
    #[must_use]
    pub fn start_offset(&self) -> u32 {
        self.start_offset
    }

    #[wasm_bindgen(getter, js_name = endNode)]
    #[must_use]
    pub fn end_node(&self) -> String {
        self.end_node.clone()
    }

    #[wasm_bindgen(getter, js_name = endOffset)]
    #[must_use]
    pub fn end_offset(&self) -> u32 {
        self.end_offset
    }
}

#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct Caret {
    node: String,
    offset: u32,
}

#[wasm_bindgen]
impl Caret {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn node(&self) -> String {
        self.node.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn offset(&self) -> u32 {
        self.offset
    }
}

#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct CellTextRange {
    found: bool,
    start_node: String,
    start_offset: u32,
    end_node: String,
    end_offset: u32,
}

impl CellTextRange {
    fn none() -> Self {
        Self {
            found: false,
            start_node: String::new(),
            start_offset: 0,
            end_node: String::new(),
            end_offset: 0,
        }
    }

    fn new(start_node: NodeId, end_node: NodeId, end_offset: u32) -> Self {
        Self {
            found: true,
            start_node: start_node.to_string(),
            start_offset: 0,
            end_node: end_node.to_string(),
            end_offset,
        }
    }
}

#[wasm_bindgen]
impl CellTextRange {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn found(&self) -> bool {
        self.found
    }

    #[wasm_bindgen(getter, js_name = startNode)]
    #[must_use]
    pub fn start_node(&self) -> String {
        self.start_node.clone()
    }

    #[wasm_bindgen(getter, js_name = startOffset)]
    #[must_use]
    pub fn start_offset(&self) -> u32 {
        self.start_offset
    }

    #[wasm_bindgen(getter, js_name = endNode)]
    #[must_use]
    pub fn end_node(&self) -> String {
        self.end_node.clone()
    }

    #[wasm_bindgen(getter, js_name = endOffset)]
    #[must_use]
    pub fn end_offset(&self) -> u32 {
        self.end_offset
    }
}

fn word_bounds(text: &str, offset: usize) -> Option<(usize, usize)> {
    use unicode_segmentation::UnicodeSegmentation;
    for (start, word) in text.unicode_word_indices() {
        let end = start + word.len();
        if (start..=end).contains(&offset) {
            return Some((start, end));
        }
    }
    None
}

fn next_word_boundary(text: &str, offset: usize) -> Option<usize> {
    use unicode_segmentation::UnicodeSegmentation;
    text.unicode_word_indices()
        .map(|(start, word)| start + word.len())
        .find(|&end| end > offset)
}

fn prev_word_boundary(text: &str, offset: usize) -> Option<usize> {
    use unicode_segmentation::UnicodeSegmentation;
    text.unicode_word_indices()
        .map(|(start, _)| start)
        .rfind(|&start| start < offset)
}

fn pages_to_repaint(update: &LayoutUpdate) -> Vec<u32> {
    match (&update.changed_pages, &update.previous) {
        (Some(changed), _) => changed.clone().map(|index| index as u32).collect(),
        (None, Some(previous)) => dirty_pages(previous, &update.layout),
        (None, None) => (0..update.layout.pages.len() as u32).collect(),
    }
}

fn dirty_pages(old: &PaginatedLayout, new: &PaginatedLayout) -> Vec<u32> {
    let max = old.pages.len().max(new.pages.len());
    (0..max)
        .filter(|&i| old.pages.get(i) != new.pages.get(i))
        .map(|i| i as u32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::edit::find_paragraph;

    fn body_paragraphs(doc: &WasmDocument) -> Vec<(NodeId, String)> {
        doc.document
            .body()
            .iter()
            .filter_map(|block| match block {
                BlockNode::Paragraph(paragraph) => {
                    Some((paragraph.id, doc.paragraph_text(paragraph.id)))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn only_a_paragraph_with_a_body_after_its_initial_can_carry_a_drop_cap() {
        assert!(
            drop_cap_cut("").is_err(),
            "an empty paragraph has no initial"
        );
        assert!(
            drop_cap_cut("D").is_err(),
            "a one-character paragraph has no body to wrap beside the initial"
        );
        assert_eq!(
            drop_cap_cut("Draft").unwrap(),
            1,
            "ASCII initial is one byte"
        );
        assert_eq!(
            drop_cap_cut("Édouard").unwrap(),
            2,
            "É is two bytes — cutting at 1 would split the character"
        );
        assert_eq!(drop_cap_cut("書道").unwrap(), 3, "書 is three bytes");
    }

    fn read_line_numbering(doc: &WasmDocument, node: &str) -> serde_json::Value {
        serde_json::from_str(&doc.line_numbering(node)).expect("lineNumbering returns JSON")
    }

    #[test]
    fn a_paragraph_after_a_section_break_is_in_the_section_that_follows_it() {
        let d = wasm_document(orientation_change_document());
        let first = sections_id(900).to_string();
        let second = sections_id(901).to_string();

        for (paragraph, expected, why) in [
            (1_u64, &first, "before any break"),
            (4, &first, "carries the break, so it ENDS the first section"),
            (5, &second, "the first paragraph of the second section"),
            (6, &second, "still in the second section"),
        ] {
            let node = sections_id(paragraph).to_string();
            assert_eq!(
                read_line_numbering(&d, &node)["section"]
                    .as_str()
                    .expect("a section id"),
                expected,
                "paragraph {paragraph} ({why})"
            );
        }
    }

    #[test]
    fn a_watermark_reaches_every_section_not_just_the_caret_s() {
        let mut doc = wasm_document(orientation_change_document());
        assert!(
            doc.document.definitions().sections.len() >= 2,
            "this fixture changes orientation mid-document, which is two sections"
        );
        let node = sections_id(1).to_string();
        let section = read_line_numbering(&doc, &node)["section"]
            .as_str()
            .expect("a section id")
            .to_owned();

        doc.set_watermark(&format!(
            r##"{{"section":"{section}","kind":"text","text":"DRAFT","color":"#c0c0c0","layout":"diagonal","semiTransparent":true}}"##
        ))
        .expect("apply a watermark");

        for (index, boundary) in doc.document.definitions().sections.iter().enumerate() {
            assert!(
                boundary.watermark.is_some(),
                "section {} carries no watermark, so the stamp stops there",
                index + 1
            );
        }

        doc.undo().expect("undo the watermark");
        for (index, boundary) in doc.document.definitions().sections.iter().enumerate() {
            assert!(
                boundary.watermark.is_none(),
                "section {} kept its watermark after a single undo",
                index + 1
            );
        }
    }

    #[test]
    fn document_stats_counts_characters_with_and_without_spaces() {
        let doc = open_document(b"Hello world\nab c\n").expect("auto-detect plain text");
        let s = doc.document_stats();
        assert_eq!(s.words(), 4, "whitespace-delimited words");
        assert_eq!(s.characters(), 13, "characters excluding whitespace");
        assert_eq!(
            s.characters_with_spaces(),
            15,
            "characters including in-paragraph spaces"
        );
        assert!(
            s.characters_with_spaces() >= s.characters(),
            "with-spaces is never below no-spaces"
        );
    }

    #[test]
    fn format_neutral_host_opens_text_and_round_trips_through_odt() {
        let mut doc = open_document(b"Alpha\nBeta\n").expect("auto-detect plain text");
        assert_eq!(doc.source_format(), formats::TEXT);
        assert_eq!(doc.import_report_json(), "{\"entries\":[]}");
        assert_eq!(
            doc.available_export_formats(),
            vec![
                formats::PDF,
                formats::NORMALIZED_JSON,
                formats::ODT,
                formats::DOCX,
                formats::DOTX,
                formats::HTML,
                formats::MARKDOWN,
                formats::TEXT,
            ]
        );

        let artifact = doc
            .export_as_inner(formats::ODT, "semantic")
            .expect("export text model as ODT");
        assert_eq!(artifact.format, formats::ODT);
        assert_eq!(
            artifact.mime_type,
            "application/vnd.oasis.opendocument.text"
        );
        assert_eq!(artifact.suggested_extension, "odt");
        assert_eq!(artifact.report_json, "{\"entries\":[]}");

        let reopened = open_document(&artifact.bytes).expect("auto-detect emitted ODT");
        assert_eq!(reopened.source_format(), formats::ODT);
        let paragraphs = reopened
            .document
            .body()
            .iter()
            .filter_map(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(node_plain_text(&paragraph.inlines)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(paragraphs, ["Alpha", "Beta", ""]);
    }

    #[test]
    fn exact_export_requires_retained_unchanged_matching_source() {
        let original = b"Alpha\r\nBeta\n";
        let mut doc = open_document(original).expect("open text");
        let exact = doc
            .export_as_inner(formats::TEXT, "exact_if_unchanged")
            .expect("return retained source bytes");
        assert_eq!(exact.bytes, original);

        doc.revision = 1;
        let error = doc
            .export_as_inner(formats::TEXT, "exact_if_unchanged")
            .expect_err("edited source cannot be returned as exact");
        assert!(error.contains("unchanged"), "unexpected error: {error}");
    }

    #[test]
    fn explicit_format_selection_validates_the_selected_adapter() {
        let odt = FormatId::new(formats::ODT).unwrap();
        let error = open_document_as(b"plain text", FormatSelection::Explicit(odt))
            .expect_err("plain text is not an ODT package");
        assert!(
            error.contains("import document"),
            "unexpected error: {error}"
        );
    }

    fn text_of_lines(lines: usize) -> Vec<u8> {
        "examplefile.com - Sample Files\r\n"
            .repeat(lines)
            .into_bytes()
    }

    #[test]
    fn an_oversized_text_document_is_refused_with_a_readable_reason() {
        let lines = MAX_VIEWER_BLOCKS + 1;
        let bytes = text_of_lines(lines);
        let error = open_document(&bytes).expect_err("must refuse");
        assert!(
            error.contains(&thousands(lines + 1)),
            "no real size: {error}"
        );
        assert!(
            error.contains(&thousands(MAX_VIEWER_BLOCKS)),
            "no limit: {error}"
        );
        assert!(
            error.contains("Split it into smaller documents"),
            "no way out: {error}"
        );
        assert!(
            !error.to_lowercase().contains("unreachable"),
            "leaks a trap name: {error}"
        );
        assert!(
            !error.contains("limit text_paragraphs"),
            "leaks an internal limit name: {error}"
        );
    }

    #[test]
    fn an_absurdly_large_input_is_refused_quickly() {
        let lines = MAX_VIEWER_BLOCKS + 1;
        let bytes = text_of_lines(lines);
        let started = std::time::Instant::now();
        let error = open_document(&bytes).expect_err("must refuse");
        assert!(error.contains(&thousands(lines + 1)), "{error}");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(15),
            "refusing took {:?}; it must not import first",
            started.elapsed(),
        );
    }

    #[test]
    fn an_oversized_package_is_refused_after_import() {
        use crate::docs::model::v1::Definitions;
        let id = |n: u64| NodeId::from_parts(n, 158).unwrap();
        let blocks: Vec<BlockNode> = (0..=(MAX_VIEWER_BLOCKS as u64))
            .map(|n| {
                BlockNode::Paragraph(Paragraph {
                    id: id(n + 2),
                    properties: ParagraphProperties::default().into(),
                    inlines: Vec::new(),
                })
            })
            .collect();
        let document = Document::new(id(1), blocks, Definitions::default()).expect("valid");
        let package = write_document(&document, &BTreeMap::new()).expect("write");
        assert!(
            package.starts_with(b"PK"),
            "the guard under test is the package one"
        );

        let error = open_document(&package).expect_err("must refuse");
        assert!(
            error.contains(&thousands(MAX_VIEWER_BLOCKS + 1)),
            "no real size: {error}"
        );
        assert!(
            error.contains("browser editor can hold in memory"),
            "{error}"
        );
    }

    #[test]
    fn a_document_just_inside_the_ceiling_opens() {
        let doc = open_document(&text_of_lines(1_000)).expect("must open");
        assert!(doc.page_count() > 0);
    }

    const PHONE_COLUMN: i32 = 5_400;
    const PHONE_TILE: i32 = 2_880;
    const PHONE_GUTTER: i32 = 360;

    #[test]
    fn a_windowed_document_is_refused_reflow_with_the_reason() {
        let mut doc = open_windowed(600);
        let tiles_before = doc.page_count();

        let reason = doc
            .set_layout_view_inner(PHONE_COLUMN, PHONE_TILE, PHONE_GUTTER)
            .expect_err("a windowed body cannot be reflowed");
        assert_eq!(reason, windowed_not_available("Reflow"));
        assert!(
            reason.contains(&thousands(MAX_WHOLE_LAYOUT_BLOCKS)),
            "the refusal names the limit it is about: {reason}"
        );
        assert!(
            doc.layout.is_windowed() && doc.page_count() == tiles_before,
            "a refused reflow changed the layout anyway"
        );
        let view: LayoutViewJson =
            serde_json::from_str(&doc.layout_view()).expect("the view serializes");
        assert!(!view.reflow, "the getter reported a view that was refused");

        doc.set_layout_view_inner(0, 0, 0)
            .expect("returning to paper is always available");
    }

    const TEST_WHOLE_CEILING: usize = 8;

    fn open_windowed(lines: usize) -> WasmDocument {
        let doc = open_document_bounded(
            &text_of_lines(lines),
            FormatSelection::Auto,
            TEST_WHOLE_CEILING,
        )
        .expect("must open");
        assert!(
            doc.layout.is_windowed(),
            "this fixture must reach the windowed path, or the test below proves nothing"
        );
        doc
    }

    fn open_whole(lines: usize) -> WasmDocument {
        let doc = open_document_bounded(&text_of_lines(lines), FormatSelection::Auto, usize::MAX)
            .expect("must open");
        assert!(
            !doc.layout.is_windowed(),
            "the control must not be windowed"
        );
        doc
    }

    #[test]
    fn every_page_of_a_windowed_document_equals_the_whole_layout_field_for_field() {
        let lines = 600;
        let mut windowed = open_windowed(lines);
        let whole = open_whole(lines);
        let total = whole.page_count();
        assert!(
            total > 6,
            "the fixture must be longer than one window ({total} pages)"
        );
        assert_eq!(
            windowed.page_count(),
            total,
            "a windowed document must report the document's page count"
        );

        let order: Vec<u32> = (0..total)
            .chain((0..total).rev())
            .chain([total / 2, 0, total - 1])
            .collect();
        for index in order {
            assert!(
                windowed.ensure_page_resident(index)
                    || windowed.body_page_at(index as usize).is_some(),
                "page {index} was neither resident nor brought in"
            );
            let got = windowed
                .body_page_at(index as usize)
                .unwrap_or_else(|| panic!("page {index} is not resident after the window moved"));
            let want = whole
                .body_page_at(index as usize)
                .expect("the control holds every page");
            assert_eq!(
                got, want,
                "windowed page {index} of {total} differs from the whole layout"
            );
        }
    }

    #[test]
    fn a_page_outside_the_window_rasterizes_to_the_same_pixels() {
        let lines = 600;
        let mut windowed = open_windowed(lines);
        let mut whole = open_whole(lines);
        let total = whole.page_count();
        let dpi = 24.0;
        for index in [total - 1, total / 2, 1, total - 1] {
            let got = windowed
                .render_page_inner(index, dpi)
                .unwrap_or_else(|error| panic!("windowed render of page {index}: {error}"));
            let want = whole
                .render_page_inner(index, dpi)
                .unwrap_or_else(|error| panic!("whole render of page {index}: {error}"));
            assert_eq!(
                (got.width_px(), got.height_px()),
                (want.width_px(), want.height_px()),
                "page {index} rasterized at a different size"
            );
            assert_eq!(
                got.rgba().0,
                want.rgba().0,
                "page {index} of {total} rasterized to different pixels"
            );
        }
    }

    #[test]
    fn every_page_size_of_a_windowed_document_is_answerable_without_moving_the_window() {
        let lines = 600;
        let windowed = open_windowed(lines);
        let whole = open_whole(lines);
        let before = windowed.layout.windowed().expect("windowed").range();
        for index in 0..whole.page_count() {
            let got = windowed.page_size_inner(index).expect("windowed page size");
            let want = whole.page_size_inner(index).expect("whole page size");
            assert_eq!(
                (got.width_twip(), got.height_twip()),
                (want.width_twip(), want.height_twip()),
                "page {index} reported a different box"
            );
        }
        assert_eq!(
            windowed.layout.windowed().expect("windowed").range(),
            before,
            "asking every page's size must not have moved the window"
        );
    }

    #[test]
    fn a_windowed_document_reports_the_documents_page_count_not_the_windows() {
        let lines = 600;
        let windowed = open_windowed(lines);
        let whole = open_whole(lines);
        assert_eq!(windowed.page_count(), whole.page_count());
        assert_eq!(windowed.document_stats().pages(), whole.page_count());
        let resident = windowed.layout.resident().page_count();
        assert!(
            resident < whole.page_count() as usize,
            "the window must be smaller than the document, or this test is vacuous \
             ({resident} resident of {} pages)",
            whole.page_count()
        );
    }

    #[test]
    fn a_windowed_document_refuses_to_edit_and_says_why() {
        let mut doc = open_windowed(600);
        let before = doc.document_stats().words();
        let first = doc
            .ordered_paragraphs()
            .first()
            .expect("the document has paragraphs")
            .0;
        let message = doc
            .apply(Operation::InsertText {
                at: Pos::new(first, 0),
                text: "x".to_string(),
            })
            .expect_err("a windowed document must refuse an edit");
        assert!(
            message.contains("one page-window at a time"),
            "the refusal must say why: {message}"
        );
        assert!(
            message.contains(&thousands(MAX_WHOLE_LAYOUT_BLOCKS)),
            "the refusal must name the limit: {message}"
        );
        assert_eq!(
            doc.document_stats().words(),
            before,
            "a refused edit must leave the document exactly as it was"
        );
    }

    #[test]
    fn a_windowed_document_says_editing_is_unavailable_before_it_is_asked() {
        let windowed = open_windowed(600);
        let whole = open_whole(600);
        assert!(
            whole.editing_unavailable_reason().is_empty(),
            "an ordinary document must not claim to be read-only"
        );
        let reason = windowed.editing_unavailable_reason();
        assert!(
            reason.contains("one page-window at a time"),
            "the reason must say why: {reason}"
        );
        assert_eq!(reason, windowed_not_available("Editing"));
    }

    #[test]
    fn a_windowed_document_refuses_the_show_changes_preview() {
        let mut doc = open_windowed(600);
        let error = doc
            .set_show_changes_inner(true)
            .expect_err("a windowed document must refuse the markup preview");
        assert!(error.contains("show-changes preview"), "{error}");
        assert!(!doc.showing_changes());
        doc.set_show_changes_inner(false)
            .expect("off is always allowed");
    }

    #[test]
    fn a_document_past_the_open_budget_opens_on_a_prefix_and_converges() {
        let mut doc = open_windowed(24_000);
        assert!(
            !doc.page_count_is_exact(),
            "a 24,000-block document cannot have been measured whole in a 20,000-block budget",
        );
        let prefix_pages = doc.page_count();
        assert!(prefix_pages > 0, "the prefix must be a real, usable prefix");
        assert!(
            doc.estimated_page_count() > prefix_pages,
            "an estimate equal to the measured count reads as exact and is not: {} vs {}",
            doc.estimated_page_count(),
            prefix_pages,
        );

        let mut rounds = 0;
        while !doc.extend_measures(4_000) {
            rounds += 1;
            assert!(rounds < 100, "extension did not converge");
        }
        assert!(doc.page_count_is_exact());
        assert_eq!(
            doc.estimated_page_count(),
            doc.page_count(),
            "once exact, the estimate IS the count",
        );
        assert!(
            doc.page_count() > prefix_pages,
            "measuring the rest of the document must find more pages: {} then {}",
            prefix_pages,
            doc.page_count(),
        );

        let whole = open_whole(24_000);
        assert_eq!(
            doc.page_count(),
            whole.page_count(),
            "a document measured in the background must end up the same document",
        );
    }

    #[test]
    fn extending_a_whole_body_is_a_no_op_that_reports_completion() {
        let mut doc = open_whole(600);
        let before = doc.page_count();
        assert!(doc.extend_measures(1_000));
        assert!(doc.page_count_is_exact());
        assert_eq!(doc.page_count(), before);
    }

    #[test]
    fn a_group_child_move_is_scaled_into_child_space() {
        use crate::docs::model::v1::{
            Extent, GroupShape, GroupTransform, PointEmu, ShapeGeometry, WordprocessingGroup,
        };
        let id = |n: u64| NodeId::from_parts(n, 907).unwrap();
        let group = WordprocessingGroup {
            hyperlink: None,
            id: id(3),
            anchor: None,
            relative_height: None,
            extent: Extent {
                width_emu: 1_000_000,
                height_emu: 1_000_000,
            },
            transform: GroupTransform {
                offset: PointEmu { x_emu: 0, y_emu: 0 },
                extent: Extent {
                    width_emu: 1_000_000,
                    height_emu: 1_000_000,
                },
                child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                child_extent: Extent {
                    width_emu: 2_000_000,
                    height_emu: 2_000_000,
                },
                flip_h: false,
                flip_v: false,
                rotation: None,
            },
            children: vec![GroupChild::Shape(GroupShape {
                hyperlink: None,
                id: id(4),
                offset: PointEmu { x_emu: 0, y_emu: 0 },
                extent: Extent {
                    width_emu: 100_000,
                    height_emu: 100_000,
                },
                geometry: ShapeGeometry::Rectangle,
                preset: None,
                adjustments: Vec::new(),
                path: None,
                fill: None,
                stroke: None,
                flip_h: false,
                flip_v: false,
                rotation: None,
                shadow: None,
            })],
        };
        let mut inlines = vec![InlineNode::Group(Box::new(group))];
        assert!(move_group_child_in_inlines(
            &mut inlines,
            id(4),
            100_000.0,
            0.0
        ));
        let InlineNode::Group(group) = &inlines[0] else {
            panic!("group");
        };
        let GroupChild::Shape(shape) = &group.children[0] else {
            panic!("shape");
        };
        assert_eq!(
            shape.offset.x_emu, 200_000,
            "a page delta of 100,000 in a group whose child space is 2x must \
             move the child 200,000 child units",
        );
    }

    #[test]
    fn a_window_is_built_when_the_host_leaves_it_and_not_before() {
        let mut doc = open_windowed(600);
        let total = doc.page_count();
        let opening = doc.layout.windowed().expect("windowed").range();
        assert!(
            opening.end > opening.start && opening.end < total as usize,
            "the opening window must be a real, partial window: {opening:?} of {total}"
        );
        assert!(
            !doc.ensure_page_resident(0),
            "page 0 is in the opening window; asking for it must build nothing"
        );

        let far = total - 1;
        assert!(
            doc.ensure_page_resident(far),
            "the last page is outside the opening window and must be built"
        );
        let moved = doc.layout.windowed().expect("windowed").range();
        assert!(
            moved.start > opening.start,
            "the window must have moved: {opening:?} -> {moved:?}"
        );
        assert!(
            !doc.ensure_page_resident(far),
            "asking for the same page again must build nothing"
        );
    }

    #[test]
    fn registering_a_font_remeasures_a_windowed_body() {
        let lines = 600;
        let mut windowed = open_windowed(lines);
        let whole = open_whole(lines);
        let before = windowed.page_count();
        windowed.register_fallback_font(
            crate::docs::layout::fonts::ROBOTO_REGULAR,
            vec!["Hani".to_string()],
        );
        assert!(windowed.layout.is_windowed(), "it must stay windowed");
        assert_eq!(windowed.page_count(), before);
        let index = before / 2;
        windowed.ensure_page_resident(index);
        assert_eq!(
            windowed.body_page_at(index as usize),
            whole.body_page_at(index as usize),
            "a re-measured window must still equal the whole layout"
        );
    }

    #[test]
    fn the_package_limits_admit_a_200_mib_file() {
        let limits = viewer_limits();
        assert!(
            limits.max_input_bytes >= 200 * 1024 * 1024,
            "a 200 MiB document must be admitted; input limit is {}",
            limits.max_input_bytes,
        );
        assert!(u128::from(limits.max_total_expanded_bytes) >= limits.max_input_bytes as u128);
    }

    #[test]
    fn the_character_cap_cannot_refuse_a_document_the_paragraph_cap_admits() {
        let limits = viewer_text_limits();
        assert_eq!(
            limits.max_paragraphs, MAX_VIEWER_BLOCKS,
            "the paragraph cap is the ceiling the refusal message names",
        );
        let at_the_ceiling = MAX_VIEWER_BLOCKS.saturating_mul(60);
        assert!(
            limits.max_unicode_scalar_values >= at_the_ceiling,
            "{} paragraphs of 60 characters is {} scalar values, past the {} cap: \
             such a document would be refused as an undetectable format",
            MAX_VIEWER_BLOCKS,
            at_the_ceiling,
            limits.max_unicode_scalar_values,
        );
    }

    #[test]
    fn the_accessibility_projection_is_windowed_and_reports_the_whole_size() {
        let doc = open_document(&text_of_lines(5_000)).expect("open");
        let payload: serde_json::Value =
            serde_json::from_str(&doc.accessibility_tree_window(0, 600)).expect("json");
        assert_eq!(
            payload["total"].as_u64(),
            Some(5_001),
            "total is the document's real size"
        );
        assert_eq!(
            payload["blocks"].as_array().map(Vec::len),
            Some(600),
            "the window is bounded, whatever the document's size",
        );

        let later: serde_json::Value =
            serde_json::from_str(&doc.accessibility_tree_window(4_900, 600)).expect("json");
        assert_eq!(
            later["start"].as_u64(),
            Some(4_900),
            "the window starts where asked"
        );
        let tail = later["blocks"].as_array().map(Vec::len).expect("blocks");
        assert!(
            (1..=101).contains(&tail),
            "tail window projected {tail} blocks"
        );
    }

    #[test]
    fn document_wide_reads_do_not_scan_the_document_once_per_node() {
        const SMALL: usize = 400;
        const CEILING: usize = 16;

        type Read = fn(&WasmDocument);
        let reads: [(&str, Read); 8] = [
            ("documentOutline", |d| {
                let _ = d.document_outline();
            }),
            ("captionEntries — the cross-reference picker", |d| {
                let _ = d.caption_entries();
            }),
            ("captionLabels — the Insert Caption dialog", |d| {
                let _ = d.caption_labels();
            }),
            ("referenceTargets — every reference type", |d| {
                for kind in ["heading", "bookmark", "footnote", "endnote", "Figure"] {
                    let _ = d.reference_targets(kind);
                }
            }),
            ("accessibilityTreeWindow", |d| {
                let _ = d.accessibility_tree_window(0, 600);
            }),
            ("objectAt — every pointerdown", |d| {
                let _ = d.object_at(1, 1_000, 1_000);
            }),
            ("documentStats", |d| {
                let _ = d.document_stats();
            }),
            ("pageCount", |d| {
                let _ = d.page_count();
            }),
        ];

        let small = open_document(&text_of_lines(SMALL)).expect("open small");
        let large = open_document(&text_of_lines(SMALL * 2)).expect("open 2x");
        let scans = |document: &WasmDocument, read: Read| {
            crate::docs::edit::reset_document_scans();
            read(document);
            crate::docs::edit::document_scans()
        };

        for (name, read) in reads {
            let one = scans(&small, read);
            let two = scans(&large, read);
            assert!(
                one <= CEILING,
                "{name} scanned the whole document {one} times on a {SMALL}-block document; \
                 a document-wide read resolves ids once, not once per node",
            );
            assert_eq!(
                one,
                two,
                "{name} scanned the document {one} times at {SMALL} blocks and {two} times at \
                 {} — the cost grows with the document, which is the quadratic shape that hung \
                 the Outline panel",
                SMALL * 2,
            );
        }
    }

    #[test]
    fn block_index_of_locates_a_paragraph_and_rejects_a_stranger() {
        let doc = open_document(&text_of_lines(50)).expect("open");
        let ids = body_paragraph_ids(&doc);
        assert_eq!(doc.block_index_of(&ids[0]), 0);
        assert_eq!(doc.block_index_of(&ids[10]), 10);
        assert_eq!(doc.block_index_of("not-a-node"), -1);
    }

    fn docx_for_suggesting() -> Vec<u8> {
        use crate::docs::model::v1::Definitions;
        let id = |n: u64| NodeId::from_parts(n, 208).unwrap();
        let paragraph = |n: u64, text: &str| {
            BlockNode::Paragraph(Paragraph {
                id: id(n),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Run(Run {
                    id: id(n + 1),
                    properties: RunProperties::default().into(),
                    text: text.to_owned(),
                })],
            })
        };
        let document = Document::new(
            id(1),
            vec![
                paragraph(10, "Alpha"),
                paragraph(20, "Beta"),
                paragraph(30, "Gamma"),
                paragraph(40, "Delta"),
            ],
            Definitions::default(),
        )
        .expect("valid");
        write_document(&document, &BTreeMap::new()).expect("write")
    }

    fn open_for_suggesting() -> WasmDocument {
        let mut d = open_document(&docx_for_suggesting()).expect("open");
        d.set_active_author("Reviewer", None, None)
            .expect("set the review identity");
        d
    }

    #[test]
    fn suggested_enter_marks_the_leading_paragraph_mark_inserted() {
        let mut d = open_for_suggesting();
        let ids = body_paragraph_ids(&d);
        d.suggest_split(&ids[0], 2, None, None)
            .expect("suggest a split");

        let states = paragraph_states(&d);
        assert_eq!(states.len(), 5, "one paragraph became two");
        assert_eq!(states[0].0, "Al");
        assert_eq!(states[1].0, "pha");
        assert!(states[0].2, "the leading half's mark is the suggestion");
        assert!(!states[1].2, "the trailing half keeps the original mark");

        let items = revision_items(&d);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["kind"], "paragraph_mark_insertion");
        assert_eq!(items[0]["author"], "Reviewer");

        let id = items[0]["id"].as_str().unwrap().to_owned();
        d.decide_revision(&id, false).expect("reject");
        let after = paragraph_states(&d);
        assert_eq!(after.len(), 4);
        assert_eq!(after[0].0, "Alpha");
        assert!(revision_items(&d).is_empty());
    }

    #[test]
    fn suggested_paragraph_mark_deletion_merges_only_when_accepted() {
        let mut d = open_for_suggesting();
        let ids = body_paragraph_ids(&d);
        d.suggest_delete_paragraph_mark(&ids[0], None, None)
            .expect("suggest");

        assert_eq!(paragraph_states(&d).len(), 4, "nothing is merged yet");
        let items = revision_items(&d);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["kind"], "paragraph_mark_deletion");

        let id = items[0]["id"].as_str().unwrap().to_owned();
        d.decide_revision(&id, true).expect("accept");
        let states = paragraph_states(&d);
        assert_eq!(states.len(), 3);
        assert_eq!(states[0].0, "AlphaBeta");
    }

    #[test]
    fn deleting_a_pending_break_removes_it_and_another_authors_is_refused() {
        let mut d = open_for_suggesting();
        let ids = body_paragraph_ids(&d);
        d.suggest_split(&ids[0], 2, None, None).expect("split");
        assert_eq!(paragraph_states(&d).len(), 5);

        let leading = body_paragraph_ids(&d)[0].clone();
        d.suggest_delete_paragraph_mark(&leading, None, None)
            .expect("remove own break");
        let states = paragraph_states(&d);
        assert_eq!(states.len(), 4);
        assert_eq!(states[0].0, "Alpha");
        assert!(
            revision_items(&d).is_empty(),
            "no revision remains: {:?}",
            revision_items(&d)
        );

        d.suggest_split(&ids[0], 2, Some("Other".to_owned()), None)
            .expect("their split");
        let leading = body_paragraph_ids(&d)[0].clone();
        let error = d
            .suggest_delete_paragraph_mark_inner(&leading, None, None)
            .expect_err("must not overwrite another reviewer's suggestion");
        assert!(
            error.contains("Another reviewer"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn a_cross_paragraph_suggested_deletion_writes_words_shape() {
        use crate::docs::model::v1::Alignment;
        let mut d = open_for_suggesting();
        let ids = body_paragraph_ids(&d);
        d.set_alignment(&ids[0], 0, &ids[0], 0, "center")
            .expect("centre Alpha");

        d.suggest_delete_range(&ids[0], 2, &ids[1], 2, None, None)
            .expect("suggest a cross-paragraph deletion");

        let states = paragraph_states(&d);
        assert_eq!(states.len(), 4, "nothing is merged until it is accepted");
        assert!(states[0].2, "Alpha's mark is suggested deleted");
        assert!(!states[1].2, "Beta's mark is untouched");
        assert!(
            states[1].3,
            "Beta carries a pPrChange holding its own prior"
        );
        assert_eq!(
            states[1].1,
            Some(Alignment::Center),
            "Beta takes Alpha's shape"
        );

        d.set_show_changes_inner(false)
            .expect("a whole layout always allows the markup preview");
        assert_eq!(d.paragraph_text(node_id(&ids[0]).unwrap()), "Al");
        assert_eq!(d.paragraph_text(node_id(&ids[1]).unwrap()), "ta");

        d.decide_all_revisions(true).expect("accept all");
        let accepted = paragraph_states(&d);
        assert_eq!(accepted.len(), 3);
        assert_eq!(accepted[0].0, "Alta");
        assert_eq!(
            accepted[0].1,
            Some(Alignment::Center),
            "the survivor looks like Alpha"
        );
    }

    #[test]
    fn a_cross_paragraph_suggestion_rejects_and_undoes_to_the_original() {
        let mut d = open_for_suggesting();
        let ids = body_paragraph_ids(&d);
        let before = paragraph_states(&d);

        d.suggest_delete_range(&ids[0], 2, &ids[2], 3, None, None)
            .expect("suggest");
        d.undo().expect("one undo step");
        assert_eq!(paragraph_states(&d), before, "undo restores the document");
        assert!(revision_items(&d).is_empty());

        d.suggest_delete_range(&ids[0], 2, &ids[2], 3, None, None)
            .expect("suggest again");
        d.decide_all_revisions(false).expect("reject all");
        assert_eq!(paragraph_states(&d), before, "reject restores the document");
    }

    #[test]
    fn typing_over_a_cross_paragraph_selection_is_one_suggestion() {
        let mut d = open_for_suggesting();
        let ids = body_paragraph_ids(&d);
        d.suggest_replace_range(&ids[0], 2, &ids[1], 2, "X", None, None)
            .expect("suggest a replacement");

        let kinds: Vec<String> = revision_items(&d)
            .iter()
            .map(|item| item["kind"].as_str().unwrap().to_owned())
            .collect();
        assert!(kinds.contains(&"insertion".to_owned()), "kinds: {kinds:?}");
        assert!(kinds.contains(&"deletion".to_owned()), "kinds: {kinds:?}");

        d.decide_all_revisions(true).expect("accept all");
        let states = paragraph_states(&d);
        assert_eq!(states.len(), 3);
        assert_eq!(states[0].0, "AlXta");
    }

    #[test]
    fn suggested_paragraph_formatting_records_and_keeps_the_first_prior() {
        use crate::docs::model::v1::Alignment;
        let mut d = open_for_suggesting();
        let ids = body_paragraph_ids(&d);

        d.set_paragraph_tracking(true, Some("2026-09-17T00:00:00Z".to_owned()));
        d.set_alignment(&ids[0], 0, &ids[0], 0, "center")
            .expect("centre");
        d.set_paragraph_tracking(false, None);

        let states = paragraph_states(&d);
        assert_eq!(
            states[0].1,
            Some(Alignment::Center),
            "the change is applied"
        );
        assert!(states[0].3, "and recorded as a tracked change");
        let items = revision_items(&d);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["kind"], "paragraph_format");
        assert_eq!(items[0]["author"], "Reviewer");

        d.set_paragraph_tracking(true, Some("2026-09-17T00:01:00Z".to_owned()));
        d.set_alignment(&ids[0], 0, &ids[0], 0, "right")
            .expect("right-align");
        d.set_paragraph_tracking(false, None);
        assert_eq!(revision_items(&d).len(), 1, "still one suggestion, not two");

        let id = revision_items(&d)[0]["id"].as_str().unwrap().to_owned();
        d.decide_revision(&id, false).expect("reject");
        let rejected = paragraph_states(&d);
        assert_eq!(
            rejected[0].1, None,
            "reject restores the alignment review started from"
        );
        assert!(!rejected[0].3);
    }

    #[test]
    fn unchecking_a_toggle_removes_a_direct_on_but_cancels_an_inherited_one() {
        let mut direct_on = Some(true);
        toggle_paragraph_flag(&mut direct_on, false);
        assert_eq!(
            direct_on, None,
            "unchecking must undo a direct on exactly, or check-then-uncheck              leaves a spurious tracked change"
        );

        let mut inherited = None;
        toggle_paragraph_flag(&mut inherited, false);
        assert_eq!(
            inherited,
            Some(false),
            "unchecking a flag the paragraph never asserted has to write the              cancellation; clearing to None would be a dead control"
        );

        let mut cancelled = Some(false);
        toggle_paragraph_flag(&mut cancelled, true);
        assert_eq!(cancelled, Some(true), "checking always states the flag");
    }

    #[test]
    fn formatting_back_to_the_prior_clears_the_suggestion_and_tracking_is_scoped() {
        use crate::docs::model::v1::Alignment;
        let mut d = open_for_suggesting();
        let ids = body_paragraph_ids(&d);

        d.set_paragraph_tracking(true, None);
        d.set_keep_with_next(&ids[0], 0, &ids[0], 0, true)
            .expect("keep with next");
        assert!(paragraph_states(&d)[0].3, "the change is tracked");
        d.set_keep_with_next(&ids[0], 0, &ids[0], 0, false)
            .expect("and back off");
        d.set_paragraph_tracking(false, None);
        assert!(
            !paragraph_states(&d)[0].3,
            "a change back to the prior tracks nothing"
        );
        assert!(revision_items(&d).is_empty());

        d.set_alignment(&ids[0], 0, &ids[0], 0, "center")
            .expect("centre untracked");
        assert_eq!(paragraph_states(&d)[0].1, Some(Alignment::Center));
        assert!(!paragraph_states(&d)[0].3);
        assert!(revision_items(&d).is_empty());
    }

    fn docx_with_paragraph_revisions() -> Vec<u8> {
        use crate::docs::model::v1::{
            Alignment, Definitions, MarkRevision, MarkRevisionKind, PropChange,
        };
        let id = |n: u64| NodeId::from_parts(n, 108).unwrap();
        let mark = |kind, revision: &str| {
            Box::new(MarkRevision {
                kind,
                author: Some("Word Reviewer".to_owned()),
                date: Some("2026-09-17T00:00:00Z".to_owned()),
                revision_id: Some(revision.to_owned()),
            })
        };
        let paragraph = |n: u64, text: &str, properties: ParagraphProperties| {
            BlockNode::Paragraph(Paragraph {
                id: id(n),
                properties: properties.into(),
                inlines: vec![InlineNode::Run(Run {
                    id: id(n + 1),
                    properties: RunProperties::default().into(),
                    text: text.to_owned(),
                })],
            })
        };
        let document = Document::new(
            id(1),
            vec![
                paragraph(
                    10,
                    "Alpha",
                    ParagraphProperties {
                        mark_revision: Some(mark(MarkRevisionKind::Deletion, "3")),
                        ..ParagraphProperties::default()
                    },
                ),
                paragraph(
                    20,
                    "Beta",
                    ParagraphProperties {
                        alignment: Some(Alignment::Center),
                        prop_change: Some(Box::new(PropChange {
                            author: Some("Word Reviewer".to_owned()),
                            date: Some("2026-09-17T00:00:00Z".to_owned()),
                            revision_id: Some("4".to_owned()),
                            editor_group: None,
                            prior: Box::new(ParagraphProperties::default()),
                        })),
                        ..ParagraphProperties::default()
                    },
                ),
                paragraph(
                    30,
                    "Gamma",
                    ParagraphProperties {
                        alignment: Some(Alignment::End),
                        mark_revision: Some(mark(MarkRevisionKind::Insertion, "5")),
                        ..ParagraphProperties::default()
                    },
                ),
                paragraph(
                    40,
                    "Delta",
                    ParagraphProperties {
                        alignment: Some(Alignment::Justify),
                        ..ParagraphProperties::default()
                    },
                ),
            ],
            Definitions::default(),
        )
        .expect("the probe document is valid");
        write_document(&document, &BTreeMap::new()).expect("write the probe package")
    }

    fn paragraph_states(
        d: &WasmDocument,
    ) -> Vec<(
        String,
        Option<crate::docs::model::v1::Alignment>,
        bool,
        bool,
    )> {
        d.document
            .body()
            .iter()
            .filter_map(|block| match block {
                BlockNode::Paragraph(p) => Some((
                    p.inlines
                        .iter()
                        .filter_map(|inline| match inline {
                            InlineNode::Run(run) => Some(run.text.as_str()),
                            _ => None,
                        })
                        .collect::<String>(),
                    p.properties.alignment,
                    p.properties.mark_revision.is_some(),
                    p.properties.prop_change.is_some(),
                )),
                _ => None,
            })
            .collect()
    }

    fn revision_items(d: &WasmDocument) -> Vec<serde_json::Value> {
        serde_json::from_str(&d.list_revisions()).expect("typed revision list")
    }

    fn body_paragraph_ids(d: &WasmDocument) -> Vec<String> {
        d.document
            .body()
            .iter()
            .filter_map(|block| match block {
                BlockNode::Paragraph(p) => Some(p.id.to_string()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn paragraph_level_revisions_from_a_word_document_are_listed() {
        let d = open_document(&docx_with_paragraph_revisions()).expect("open");
        let ids = body_paragraph_ids(&d);
        let items = revision_items(&d);
        let kinds: Vec<(String, String)> = items
            .iter()
            .map(|item| {
                (
                    item["id"].as_str().unwrap().to_owned(),
                    item["kind"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                (
                    format!("{}:mark", ids[0]),
                    "paragraph_mark_deletion".to_owned()
                ),
                (format!("{}:format", ids[1]), "paragraph_format".to_owned()),
                (
                    format!("{}:mark", ids[2]),
                    "paragraph_mark_insertion".to_owned()
                ),
            ],
        );
        assert_eq!(items[0]["anchor"]["start"], 5);
        assert_eq!(items[0]["anchor"]["end"], 5);
        assert_eq!(items[0]["author"], "Word Reviewer");
        let delta = items[1]["formattingDelta"]
            .as_array()
            .expect("a delta list");
        assert_eq!(delta.len(), 1, "only alignment changed: {delta:?}");
        assert_eq!(delta[0]["property"], "alignment");
        assert_eq!(delta[0]["before"], serde_json::Value::Null);
        assert_eq!(delta[0]["after"], "center");
    }

    #[test]
    fn accepting_a_deleted_paragraph_mark_merges_into_the_next_with_its_properties() {
        use crate::docs::model::v1::Alignment;
        let mut d = open_document(&docx_with_paragraph_revisions()).expect("open");
        let before = paragraph_states(&d);
        let first = body_paragraph_ids(&d)[0].clone();

        d.decide_revision(&format!("{first}:mark"), true)
            .expect("accept the deletion");
        let after = paragraph_states(&d);
        assert_eq!(after.len(), 3, "two paragraphs became one");
        assert_eq!(after[0].0, "AlphaBeta");
        assert_eq!(
            after[0].1,
            Some(Alignment::Center),
            "the following paragraph's alignment survives"
        );
        assert!(
            !after[0].2,
            "the merged paragraph carries no mark revision of its own"
        );
        assert!(
            after[0].3,
            "Beta's pending formatting change is untouched by the merge"
        );

        d.undo().expect("one undo step");
        assert_eq!(
            paragraph_states(&d),
            before,
            "undo restores both paragraphs exactly"
        );
    }

    #[test]
    fn an_inserted_paragraph_mark_merges_on_reject_and_stays_on_accept() {
        use crate::docs::model::v1::Alignment;
        let mut d = open_document(&docx_with_paragraph_revisions()).expect("open");
        let third = body_paragraph_ids(&d)[2].clone();

        d.decide_revision(&format!("{third}:mark"), false)
            .expect("reject the insertion");
        let rejected = paragraph_states(&d);
        assert_eq!(rejected.len(), 3);
        assert_eq!(rejected[2].0, "GammaDelta");
        assert_eq!(
            rejected[2].1,
            Some(Alignment::Justify),
            "the original mark was Delta's"
        );
        d.undo().expect("undo");

        d.decide_revision(&format!("{third}:mark"), true)
            .expect("accept the insertion");
        let accepted = paragraph_states(&d);
        assert_eq!(accepted.len(), 4, "the split stays");
        assert_eq!(
            accepted[2],
            ("Gamma".to_owned(), Some(Alignment::End), false, false)
        );
    }

    #[test]
    fn a_paragraph_formatting_change_restores_on_reject_and_keeps_on_accept() {
        use crate::docs::model::v1::Alignment;
        let mut d = open_document(&docx_with_paragraph_revisions()).expect("open");
        let second = body_paragraph_ids(&d)[1].clone();

        d.decide_revision(&format!("{second}:format"), false)
            .expect("reject");
        assert_eq!(
            paragraph_states(&d)[1],
            ("Beta".to_owned(), None, false, false)
        );
        d.undo().expect("undo");
        assert_eq!(
            paragraph_states(&d)[1],
            ("Beta".to_owned(), Some(Alignment::Center), false, true)
        );

        d.decide_revision(&format!("{second}:format"), true)
            .expect("accept");
        assert_eq!(
            paragraph_states(&d)[1],
            ("Beta".to_owned(), Some(Alignment::Center), false, false)
        );
    }

    #[test]
    fn accept_all_and_reject_all_decide_paragraph_level_revisions() {
        use crate::docs::model::v1::Alignment;
        let mut d = open_document(&docx_with_paragraph_revisions()).expect("open");
        let before = paragraph_states(&d);

        d.decide_all_revisions(true).expect("accept all");
        assert_eq!(
            paragraph_states(&d),
            vec![
                (
                    "AlphaBeta".to_owned(),
                    Some(Alignment::Center),
                    false,
                    false
                ),
                ("Gamma".to_owned(), Some(Alignment::End), false, false),
                ("Delta".to_owned(), Some(Alignment::Justify), false, false),
            ],
        );
        assert!(
            revision_items(&d).is_empty(),
            "Accept All leaves no revision behind"
        );
        d.undo().expect("one undo step");
        assert_eq!(paragraph_states(&d), before);

        d.decide_all_revisions(false).expect("reject all");
        assert_eq!(
            paragraph_states(&d),
            vec![
                ("Alpha".to_owned(), None, false, false),
                ("Beta".to_owned(), None, false, false),
                (
                    "GammaDelta".to_owned(),
                    Some(Alignment::Justify),
                    false,
                    false
                ),
            ],
        );
        assert!(revision_items(&d).is_empty());
    }

    #[test]
    fn a_merging_mark_with_nothing_after_it_clears_instead_of_deleting() {
        use crate::docs::model::v1::{MarkRevision, MarkRevisionKind};
        let mut d = open_document(&docx_with_paragraph_revisions()).expect("open");
        let last = body_paragraph_ids(&d)[3].clone();
        let node = node_id(&last).unwrap();
        let mut properties = find_paragraph_any(&d.document, node)
            .unwrap()
            .properties
            .clone();
        properties.mark_revision = Some(Box::new(MarkRevision {
            kind: MarkRevisionKind::Deletion,
            author: None,
            date: None,
            revision_id: None,
        }));
        d.apply_action_as(
            vec![Operation::SetParagraphProperties {
                node,
                properties: Box::new(properties.get().clone()),
            }],
            HistoryKind::Review,
        )
        .expect("give the last paragraph a deleted mark");

        d.decide_revision(&format!("{last}:mark"), true)
            .expect("accept");
        let states = paragraph_states(&d);
        assert_eq!(states.len(), 4, "no paragraph was removed");
        assert_eq!(states[3].0, "Delta", "no text was removed");
        assert!(!states[3].2, "the revision is resolved");
    }

    #[test]
    fn revision_ids_are_not_reused_from_paragraph_level_revisions() {
        let d = open_document(&docx_with_paragraph_revisions()).expect("open");
        let mut allocator = RevisionIdAllocator::from_document(&d.document);
        let allocated: Vec<String> = (0..8).map(|_| allocator.allocate().unwrap()).collect();
        for taken in ["3", "4", "5"] {
            assert!(
                !allocated.iter().any(|id| id == taken),
                "allocated {taken}, already used by an imported paragraph revision: {allocated:?}",
            );
        }
    }

    fn docx_with_embedded_font(font_key: &str) -> Vec<u8> {
        use crate::docs::model::v1::{
            Definitions, EmbeddedFace, EmbeddedFontSet, FontDescriptor, FontSig,
        };

        let digits: Vec<u32> = font_key.chars().filter_map(|c| c.to_digit(16)).collect();
        let key: Vec<u8> = digits
            .chunks(2)
            .map(|pair| (pair[0] * 16 + pair[1]) as u8)
            .rev()
            .collect();
        let mut face = crate::docs::layout::fonts::LIBERATION_MONO_REGULAR.to_vec();
        for (index, byte) in face.iter_mut().take(32).enumerate() {
            *byte ^= key[index % 16];
        }

        let id = |n: u64| NodeId::from_parts(n, 77).unwrap();
        let document = Document::new(
            id(1),
            vec![BlockNode::Paragraph(Paragraph {
                id: id(10),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Run(Run {
                    id: id(11),
                    properties: RunProperties::default().into(),
                    text: "iiiWWW".to_owned(),
                })],
            })],
            Definitions {
                font_table: vec![FontDescriptor {
                    name: "Misty Docs Embedded Probe".to_owned(),
                    alt_name: None,
                    panose1: None,
                    charset: None,
                    family: None,
                    pitch: None,
                    sig: FontSig::default(),
                    not_true_type: false,
                    embedded: EmbeddedFontSet {
                        regular: Some(EmbeddedFace {
                            font_key: "{3EEE3167-E5B8-4798-AE48-EA6B71E31D4D}".to_owned(),
                            subsetted: false,
                            relationship_id: "rIdF1".to_owned(),
                            part_name: "word/fonts/font1.odttf".to_owned(),
                        }),
                        ..EmbeddedFontSet::default()
                    },
                }],
                ..Definitions::default()
            },
        )
        .expect("the probe document is valid");

        let mut resources = BTreeMap::new();
        resources.insert("word/fonts/font1.odttf".to_owned(), face);
        write_document(&document, &resources).expect("write the probe package")
    }

    #[test]
    fn opening_a_document_with_an_embedded_font_registers_and_serves_that_face() {
        let doc = open_document(&docx_with_embedded_font(
            "{3EEE3167-E5B8-4798-AE48-EA6B71E31D4D}",
        ))
        .expect("open a document with an embedded font");

        let served: Vec<Vec<u8>> = doc
            .shaper
            .registry()
            .snapshot()
            .into_iter()
            .map(|(_, face)| face.bytes.as_slice().to_vec())
            .collect();
        assert!(
            served.iter().any(
                |bytes| bytes.as_slice() == crate::docs::layout::fonts::LIBERATION_MONO_REGULAR
            ),
            "the de-obfuscated embedded face is in the registry the renderer \
             rasterizes from",
        );
        assert!(
            !doc.import_report_json().contains("docx.font.embedded."),
            "a usable embedded face raises no finding: {}",
            doc.import_report_json(),
        );
    }

    #[test]
    fn a_corrupt_embedded_font_is_reported_and_does_not_block_opening() {
        let doc = open_document(&docx_with_embedded_font(
            "{00000000-1111-2222-3333-444444444444}",
        ))
        .expect("a corrupt embedded face must not stop the document opening");

        assert!(
            doc.page_count() >= 1,
            "the document still paginates with a substitute",
        );
        assert!(
            doc.shaper.registry().snapshot().is_empty(),
            "the unusable face was not registered",
        );
        let report = doc.import_report_json();
        assert!(
            report.contains("docx.font.embedded.not-sfnt"),
            "the failure reason reaches the host: {report}",
        );
        assert!(
            report.contains("word/fonts/font1.odttf") && report.contains("w:embedRegular"),
            "the finding names the part and the slot: {report}",
        );
    }

    #[test]
    fn internal_link_resolves_named_bookmark_marker() {
        use crate::docs::model::v1::{
            Bookmark, BookmarkStart, Definitions, Hyperlink, Run, RunProperties,
        };

        let bookmark_id = BookmarkId::new(NodeId::from_parts(70, 1).unwrap());
        let source_id = NodeId::from_parts(70, 2).unwrap();
        let target_id = NodeId::from_parts(70, 3).unwrap();
        let mut definitions = Definitions::default();
        definitions.bookmarks.insert(
            bookmark_id,
            Bookmark {
                name: "Heading_1".to_owned(),
            },
        );
        let document = Document::new(
            NodeId::from_parts(70, 10).unwrap(),
            vec![
                BlockNode::Paragraph(Paragraph {
                    id: source_id,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![InlineNode::Hyperlink(Box::new(Hyperlink {
                        id: NodeId::from_parts(70, 4).unwrap(),
                        target: HyperlinkTarget::Internal(InternalTarget {
                            anchor: "Heading_1".to_owned(),
                        }),
                        tooltip: None,
                        inlines: vec![InlineNode::Run(Run {
                            id: NodeId::from_parts(70, 5).unwrap(),
                            properties: Default::default(),
                            text: "Go".to_owned(),
                        })],
                        history: false,
                    }))],
                }),
                BlockNode::Paragraph(Paragraph {
                    id: target_id,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![
                        InlineNode::Run(Run {
                            id: NodeId::from_parts(70, 6).unwrap(),
                            properties: RunProperties::default().into(),
                            text: "Before ".to_owned(),
                        }),
                        InlineNode::BookmarkStart(BookmarkStart {
                            id: NodeId::from_parts(70, 7).unwrap(),
                            bookmark: bookmark_id,
                        }),
                        InlineNode::Run(Run {
                            id: NodeId::from_parts(70, 8).unwrap(),
                            properties: RunProperties {
                                bold: Some(true),
                                ..RunProperties::default()
                            }
                            .into(),
                            text: "Heading".to_owned(),
                        }),
                    ],
                }),
            ],
            definitions,
        )
        .expect("valid bookmarked document");

        assert_eq!(
            resolve_bookmark(&document, "Heading_1"),
            Some(ModelPos::new(target_id, 7))
        );
        assert_eq!(resolve_bookmark(&document, "missing"), None);
    }

    #[test]
    fn create_rename_delete_bookmark_round_trips_through_wasm() {
        let paragraph_id = NodeId::from_parts(70, 2).unwrap();
        let document = Document::new(
            NodeId::from_parts(70, 1).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: paragraph_id,
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Run(Run {
                    id: NodeId::from_parts(70, 3).unwrap(),
                    properties: RunProperties::default().into(),
                    text: "Hello world".to_owned(),
                })],
            })],
            crate::docs::model::v1::Definitions::default(),
        )
        .expect("valid document");
        let mut d = wasm_document(document);
        let node = paragraph_id.to_string();

        d.create_bookmark(&node, 0, &node, 5, "anchor".to_owned())
            .expect("create bookmark");
        let entries = d.bookmark_entries();
        assert_eq!(entries.len(), 1, "one bookmark registered");
        let (id, name) = entries[0].split_once('\t').expect("id\\tname");
        assert_eq!(name, "anchor");
        let id = id.to_owned();

        d.rename_bookmark(&id, "renamed".to_owned())
            .expect("rename bookmark");
        assert!(d.bookmark_entries()[0].ends_with("\trenamed"));
        d.undo().expect("undo rename");
        assert!(d.bookmark_entries()[0].ends_with("\tanchor"));

        d.delete_bookmark(&id).expect("delete bookmark");
        assert!(d.bookmark_entries().is_empty(), "bookmark removed");
        d.undo().expect("undo delete");
        let restored = d.bookmark_entries();
        assert_eq!(restored.len(), 1, "bookmark restored by undo");
        assert!(restored[0].ends_with("\tanchor"));
    }

    #[test]
    fn field_range_entries_lists_a_paragraph_spanning_field_and_not_an_inline_one() {
        let spanning = crate::docs::import::import_main_document_xml(
            br#"<w:document xmlns:w="urn:w"><w:body>
                <w:p>
                    <w:r><w:fldChar w:fldCharType="begin"/></w:r>
                    <w:r><w:instrText xml:space="preserve"> TOC \o "1-3" \h </w:instrText></w:r>
                    <w:r><w:fldChar w:fldCharType="separate"/></w:r>
                </w:p>
                <w:p><w:r><w:t>First chapter</w:t></w:r></w:p>
                <w:p><w:r><w:t>Second chapter</w:t></w:r>
                     <w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
            </w:body></w:document>"#,
            crate::docs::import::ImportConfig::default(),
        )
        .expect("import")
        .document;
        let document = wasm_document(spanning);
        let entries = document.field_range_entries();
        assert_eq!(
            entries.len(),
            1,
            "one paragraph-spanning field: {entries:?}"
        );
        let (id, instruction) = entries[0].split_once('\t').expect("id\\tinstruction");
        assert_eq!(instruction, r#" TOC \o "1-3" \h "#);
        assert_eq!(id.len(), 32, "the 32-hex node id, as bookmarkEntries gives");

        let inline = crate::docs::import::import_main_document_xml(
            br#"<w:document xmlns:w="urn:w"><w:body><w:p><w:r>
                <w:fldChar w:fldCharType="begin"/>
                <w:instrText xml:space="preserve"> TOC \o "1-3" \h </w:instrText>
                <w:fldChar w:fldCharType="separate"/>
                <w:t>Update this field in Word.</w:t>
                <w:fldChar w:fldCharType="end"/>
            </w:r></w:p></w:body></w:document>"#,
            crate::docs::import::ImportConfig::default(),
        )
        .expect("import")
        .document;
        assert!(
            wasm_document(inline).field_range_entries().is_empty(),
            "an inline field is not a range"
        );
    }

    #[test]
    fn field_range_spans_names_the_paragraphs_the_field_covers() {
        let document = crate::docs::import::import_main_document_xml(
            br#"<w:document xmlns:w="urn:w"><w:body>
                <w:p><w:r><w:t>Before the table</w:t></w:r></w:p>
                <w:p>
                    <w:r><w:fldChar w:fldCharType="begin"/></w:r>
                    <w:r><w:instrText xml:space="preserve"> TOC \o "1-3" \h </w:instrText></w:r>
                    <w:r><w:fldChar w:fldCharType="separate"/></w:r>
                    <w:r><w:t>First chapter</w:t></w:r>
                </w:p>
                <w:p><w:r><w:t>Second chapter</w:t></w:r></w:p>
                <w:p><w:r><w:t>Third chapter</w:t></w:r>
                     <w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
                <w:p><w:r><w:t>After the table</w:t></w:r></w:p>
            </w:body></w:document>"#,
            crate::docs::import::ImportConfig::default(),
        )
        .expect("import")
        .document;
        let body: Vec<String> = document
            .body()
            .iter()
            .filter_map(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(paragraph.id.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(body.len(), 5, "five body paragraphs: {body:?}");

        let d = wasm_document(document);
        let spans = d.field_range_spans();
        assert_eq!(spans.len(), 1, "one paragraph-spanning field: {spans:?}");
        let parts: Vec<&str> = spans[0].split('\t').collect();
        assert_eq!(parts.len(), 3, "id\\tinstruction\\tnodes: {spans:?}");
        assert_eq!(parts[1], r#" TOC \o "1-3" \h "#);
        let covered: Vec<&str> = parts[2].split(' ').collect();
        assert_eq!(
            covered,
            [&body[1], &body[2], &body[3]],
            "the span runs from the paragraph holding `begin` to the one holding \
             `end`, inclusive, and stops there"
        );
        assert!(
            !covered.contains(&body[0].as_str()) && !covered.contains(&body[4].as_str()),
            "a paragraph outside the markers is outside the field"
        );

        let entries = d.field_range_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].split('\t').next(),
            Some(parts[0]),
            "both accessors name the same field range id"
        );
    }

    fn document_with_styled_spacing(spacing: Spacing) -> Document {
        use crate::docs::model::v1::{Definitions, Style};

        let style_id = StyleId::new(NodeId::from_parts(91, 1).unwrap());
        let mut definitions = Definitions::default();
        definitions.styles.insert(
            style_id,
            Style {
                kind: StyleKind::Paragraph,
                is_default: false,
                name: Some("Spaced body".to_owned()),
                aliases: None,
                based_on: None,
                next: None,
                link: None,
                hidden: false,
                ui_priority: None,
                semi_hidden: false,
                unhide_when_used: false,
                q_format: true,
                locked: false,
                paragraph: Some(ParagraphProperties {
                    spacing: Some(spacing),
                    ..ParagraphProperties::default()
                }),
                run: None,
                table: None,
                table_row: None,
                table_cell: None,
                conditional: Vec::new(),
                custom_style: false,
            },
        );
        Document::new(
            NodeId::from_parts(91, 2).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: NodeId::from_parts(91, 3).unwrap(),
                properties: ParagraphProperties {
                    style_ref: Some(style_id),
                    ..ParagraphProperties::default()
                }
                .into(),
                inlines: vec![InlineNode::Run(Run {
                    id: NodeId::from_parts(91, 4).unwrap(),
                    properties: RunProperties::default().into(),
                    text: "Styled".to_owned(),
                })],
            })],
            definitions,
        )
        .expect("valid document")
    }

    #[test]
    fn paragraph_spacing_reports_a_value_the_paragraph_only_inherits() {
        let spacing = Spacing {
            before_twips: Some(120),
            after_twips: Some(240),
            line_percent: Some(150),
            line_rule: None,
            line_twips: None,
            before_auto: None,
            after_auto: None,
        };
        let d = wasm_document(document_with_styled_spacing(spacing));
        let paragraph = match d.document.body().first().expect("a block") {
            BlockNode::Paragraph(paragraph) => paragraph.id.to_string(),
            _ => panic!("paragraph"),
        };

        let read = d.paragraph_spacing(&paragraph);
        assert_eq!(read.before_twip(), 120, "space before came from the style");
        assert_eq!(read.after_twip(), 240, "space after came from the style");
        assert_eq!(
            read.line_percent(),
            150,
            "the menu can tick the 1.5 preset instead of ticking nothing"
        );
        assert_eq!(
            d.line_spacing_at(&paragraph),
            150,
            "the dropdown accessor agrees with the full one"
        );
        assert!(
            read.before_from_style() && read.after_from_style() && read.line_from_style(),
            "inherited is still reported AS inherited, so a host can still offer \
             to clear a direct override"
        );

        let mut d = d;
        d.set_line_spacing(&paragraph, 0, &paragraph, 0, 200)
            .expect("set line spacing");
        let overridden = d.paragraph_spacing(&paragraph);
        assert_eq!(overridden.line_percent(), 200);
        assert!(
            !overridden.line_from_style(),
            "the paragraph wrote this one itself"
        );
        assert!(
            overridden.before_from_style(),
            "the dimensions it did NOT write are still inherited"
        );
    }

    #[test]
    fn style_preview_carries_the_styles_own_spacing() {
        let spacing = Spacing {
            before_twips: Some(60),
            after_twips: Some(360),
            line_percent: None,
            line_rule: Some(crate::docs::model::v1::LineRule::Exact),
            line_twips: Some(480),
            before_auto: None,
            after_auto: None,
        };
        let d = wasm_document(document_with_styled_spacing(spacing));
        let preview = d.style_preview("Spaced body");
        assert_eq!(preview.spacing().before_twip(), 60);
        assert_eq!(preview.spacing().after_twip(), 360);
        assert_eq!(preview.spacing().line_rule(), 2, "2 = exact");
        assert_eq!(preview.spacing().line_twip(), 480);
        assert!(
            !preview.spacing().line_from_style(),
            "a style card shows the style's OWN value; there is nothing to inherit from"
        );
        assert_eq!(d.style_preview("No such style").spacing().before_twip(), -1);
    }

    #[test]
    fn parse_common_field_maps_kinds_and_rejects_unknown() {
        assert!(matches!(
            parse_common_field("page", String::new()),
            Ok(CommonField::Page)
        ));
        assert!(matches!(
            parse_common_field("NUMPAGES", String::new()),
            Ok(CommonField::NumPages)
        ));
        assert!(matches!(
            parse_common_field("Date", "x".to_owned()),
            Ok(CommonField::Date { .. })
        ));
        assert!(matches!(
            parse_common_field("time", "x".to_owned()),
            Ok(CommonField::Time { .. })
        ));
        assert!(matches!(
            parse_common_field("filename", "x".to_owned()),
            Ok(CommonField::FileName { .. })
        ));
        assert!(matches!(
            parse_common_field("author", "x".to_owned()),
            Ok(CommonField::Author { .. })
        ));
        assert!(parse_common_field("bogus", String::new()).is_err());
    }

    #[test]
    fn insert_field_then_undo_round_trips_through_wasm() {
        let paragraph_id = NodeId::from_parts(71, 2).unwrap();
        let document = Document::new(
            NodeId::from_parts(71, 1).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: paragraph_id,
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Run(Run {
                    id: NodeId::from_parts(71, 3).unwrap(),
                    properties: RunProperties::default().into(),
                    text: "Page ".to_owned(),
                })],
            })],
            crate::docs::model::v1::Definitions::default(),
        )
        .expect("valid document");
        let mut d = wasm_document(document);
        let node = paragraph_id.to_string();

        let field_count = |doc: &WasmDocument| -> usize {
            doc.document
                .body()
                .iter()
                .filter_map(|block| match block {
                    BlockNode::Paragraph(p) => Some(p),
                    _ => None,
                })
                .flat_map(|p| &p.inlines)
                .filter(|inline| matches!(inline, InlineNode::Field(_)))
                .count()
        };

        let result = d
            .insert_field(&node, 5, "page", None)
            .expect("insert page field");
        assert_eq!(result.revision(), 1);
        assert_eq!(field_count(&d), 1, "one field inserted");
        assert_eq!(d.undo_label(), "Field change");

        d.insert_field(&node, 5, "date", Some("8/6/2026".to_owned()))
            .expect("insert date field");
        assert_eq!(field_count(&d), 2, "second field inserted");

        d.undo().expect("undo date field");
        assert_eq!(field_count(&d), 1, "date field removed by undo");
        d.undo().expect("undo page field");
        assert_eq!(field_count(&d), 0, "page field removed by undo");
        d.redo().expect("redo page field");
        assert_eq!(field_count(&d), 1, "page field restored by redo");
    }

    #[test]
    fn hidden_revision_ancestors_collapse_nested_review_anchors() {
        let paragraph = NodeId::from_parts(91, 1).unwrap();
        let nested = Revision {
            id: NodeId::from_parts(91, 4).unwrap(),
            kind: RevisionKind::Insertion,
            author: Some("Reviewer".to_owned()),
            date: None,
            revision_id: Some("2".to_owned()),
            editor_group: None,
            inlines: vec![InlineNode::Run(Run {
                id: NodeId::from_parts(91, 5).unwrap(),
                properties: RunProperties::default().into(),
                text: "nested".to_owned(),
            })],
        };
        let inlines = vec![
            InlineNode::Revision(Box::new(Revision {
                id: NodeId::from_parts(91, 2).unwrap(),
                kind: RevisionKind::Deletion,
                author: Some("Reviewer".to_owned()),
                date: None,
                revision_id: Some("1".to_owned()),
                editor_group: None,
                inlines: vec![InlineNode::Revision(Box::new(nested))],
            })),
            InlineNode::Run(Run {
                id: NodeId::from_parts(91, 6).unwrap(),
                properties: RunProperties::default().into(),
                text: "A".to_owned(),
            }),
        ];
        let mut offset = 0;
        let mut items = Vec::new();
        let notes = NoteAnchorLengths::default();
        collect_review_inline(
            &notes,
            &inlines,
            paragraph,
            &mut offset,
            true,
            &BTreeMap::new(),
            &mut items,
        );
        assert_eq!(offset, 1);
        assert_eq!(items.len(), 2);
        assert!(
            items
                .iter()
                .all(|item| { item["anchor"]["start"] == 0 && item["anchor"]["end"] == 0 }),
            "a hidden ancestor suppresses every descendant's projected width"
        );
    }

    #[test]
    fn comment_inside_hidden_deletion_has_a_collapsed_projected_anchor() {
        let paragraph = NodeId::from_parts(93, 1).unwrap();
        let comment = crate::docs::model::v1::CommentId::new(NodeId::from_parts(93, 2).unwrap());
        let inlines = vec![InlineNode::Revision(Box::new(Revision {
            id: NodeId::from_parts(93, 3).unwrap(),
            kind: RevisionKind::Deletion,
            author: Some("Reviewer".to_owned()),
            date: None,
            revision_id: Some("1".to_owned()),
            editor_group: None,
            inlines: vec![
                InlineNode::CommentRangeStart(CommentRangeStart {
                    id: NodeId::from_parts(93, 4).unwrap(),
                    comment,
                }),
                InlineNode::Run(Run {
                    id: NodeId::from_parts(93, 5).unwrap(),
                    properties: RunProperties::default().into(),
                    text: "hidden".to_owned(),
                }),
                InlineNode::CommentRangeEnd(CommentRangeEnd {
                    id: NodeId::from_parts(93, 6).unwrap(),
                    comment,
                }),
            ],
        }))];
        let notes = NoteAnchorLengths::default();
        let para_len = inlines
            .iter()
            .map(|inline| inline_anchor_len(&notes, inline))
            .sum();
        let mut offset = 0;
        let mut starts = BTreeMap::new();
        let mut anchors = Vec::new();
        for inline in &inlines {
            collect_review_comment_inline(
                &notes,
                inline,
                paragraph,
                para_len,
                &mut offset,
                true,
                &mut starts,
                &mut anchors,
            );
        }
        assert_eq!(offset, 0);
        assert_eq!(anchors, vec![(comment, paragraph, 0, 0)]);
    }

    #[test]
    fn replacement_projection_drives_copy_find_stats_and_outline() {
        use crate::docs::model::v1::Definitions;

        let paragraph = NodeId::from_parts(92, 1).unwrap();
        let document = Document::new(
            NodeId::from_parts(92, 9).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: paragraph,
                properties: ParagraphProperties {
                    outline_level: Some(0),
                    ..ParagraphProperties::default()
                }
                .into(),
                inlines: vec![
                    InlineNode::Revision(Box::new(Revision {
                        id: NodeId::from_parts(92, 2).unwrap(),
                        kind: RevisionKind::Deletion,
                        author: Some("Reviewer".to_owned()),
                        date: None,
                        revision_id: Some("1".to_owned()),
                        editor_group: None,
                        inlines: vec![InlineNode::Run(Run {
                            id: NodeId::from_parts(92, 3).unwrap(),
                            properties: RunProperties::default().into(),
                            text: "obsolete words".to_owned(),
                        })],
                    })),
                    InlineNode::Revision(Box::new(Revision {
                        id: NodeId::from_parts(92, 4).unwrap(),
                        kind: RevisionKind::Insertion,
                        author: Some("Reviewer".to_owned()),
                        date: None,
                        revision_id: Some("2".to_owned()),
                        editor_group: None,
                        inlines: vec![InlineNode::Run(Run {
                            id: NodeId::from_parts(92, 5).unwrap(),
                            properties: RunProperties::default().into(),
                            text: "final heading".to_owned(),
                        })],
                    })),
                ],
            })],
            Definitions::default(),
        )
        .expect("valid replacement document");
        let shaper = ParleyShaper::new();
        let layout = paginate_document(&document, &shaper);
        let default_config = document_page_config(&document);
        let revision_ids = RevisionIdAllocator::from_document(&document);
        let d = WasmDocument {
            editing_a_form_field: false,
            form_roles: form_roles::FormRoles::default(),
            capabilities: Capabilities::local(),
            edit_context: EditContext::Body,
            document,
            layout: BodyLayout::Whole(layout),
            markup_layout: None,
            shaper,
            resources: DocumentResources::default(),
            format_state: FormatState::synthetic(),
            default_config,
            edit_ids: IdGenerator::new(0x5c),
            log: RevisionLog::default(),
            next_transaction: 0,
            typing_history: None,
            revision_ids,
            revision: 0,
            galley_cache: GalleyCache::new(),
            stats: core::cell::RefCell::default(),
            saved_styles: BTreeMap::new(),
            bullet_list: None,
            numbered_list: None,
            checklist_unchecked: None,
            checklist_checked: None,
            active_author: None,
            paragraph_tracking: None,
            marks: FormattingMarks::default(),
            folds: FoldSet::new(),
            layout_view: LayoutView::Paged,
            reflow_table_scroll: BTreeMap::new(),
        };
        let node = paragraph.to_string();

        assert_eq!(d.copy_text(&node, 0, &node, 13), "final heading");
        let caret = d.caret_rect(&node, 13);
        let hit = d
            .hit_test(
                caret[0] as u32,
                caret[1].saturating_add(10),
                caret[2].saturating_add(10),
            )
            .expect("hit at projected line end");
        assert_eq!(hit.node(), node);
        assert_eq!(hit.offset(), 13);
        assert!(!d.find_text("obsolete", &node, 0, true, false).found());
        assert!(d.find_text("final", &node, 0, true, false).found());
        assert_eq!(d.document_stats().words(), 2);
        assert_eq!(
            d.document_outline()
                .first()
                .and_then(|row| row.splitn(4, '\t').nth(3)),
            Some("final heading")
        );
    }

    #[test]
    fn review_ranges_overlap_matches_half_open_and_zero_width_rules() {
        assert!(review_ranges_overlap(0, 5, 3, 8), "overlapping ranges");
        assert!(review_ranges_overlap(2, 6, 0, 3), "reverse overlap");
        assert!(
            !review_ranges_overlap(0, 5, 5, 8),
            "adjacency is not overlap"
        );
        assert!(!review_ranges_overlap(0, 5, 6, 9), "disjoint ranges");
        assert!(
            review_ranges_overlap(0, 5, 3, 3),
            "zero-width point inside the comment range"
        );
        assert!(
            !review_ranges_overlap(0, 5, 5, 5),
            "zero-width point at the exclusive end is outside"
        );
        assert!(
            !review_ranges_overlap(2, 5, 1, 1),
            "zero-width point before the comment range"
        );
    }

    #[test]
    fn shared_language_is_the_tag_every_run_agrees_on() {
        use crate::docs::model::v1::{Definitions, Language, RunProperties};

        let paragraph_id = NodeId::from_parts(114, 1).unwrap();
        let tagged = |tag: &str| RunProperties {
            language: Some(Language {
                value: Some(tag.to_owned()),
                ..Language::default()
            }),
            ..RunProperties::default()
        };
        let document = Document::new(
            NodeId::from_parts(114, 9).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: paragraph_id,
                properties: ParagraphProperties::default().into(),
                inlines: vec![
                    InlineNode::Run(Run {
                        id: NodeId::from_parts(114, 2).unwrap(),
                        properties: tagged("en-GB").into(),
                        text: "Hello ".to_owned(),
                    }),
                    InlineNode::Run(Run {
                        id: NodeId::from_parts(114, 3).unwrap(),
                        properties: tagged("fr-FR").into(),
                        text: "bonjour".to_owned(),
                    }),
                    InlineNode::Run(Run {
                        id: NodeId::from_parts(114, 4).unwrap(),
                        properties: RunProperties::default().into(),
                        text: "plain".to_owned(),
                    }),
                ],
            })],
            Definitions::default(),
        )
        .expect("valid document");

        assert_eq!(
            shared_language_in_range(&document, paragraph_id, 0, 6),
            "en-GB",
            "a range inside one tagged run reports that run's language"
        );
        assert_eq!(
            shared_language_in_range(&document, paragraph_id, 6, 13),
            "fr-FR",
            "and so does the next one, rather than the paragraph's first"
        );
        assert_eq!(
            shared_language_in_range(&document, paragraph_id, 0, 13),
            "",
            "a range that MIXES languages reports none, so the caller asks again"
        );
        assert_eq!(
            shared_language_in_range(&document, paragraph_id, 13, 18),
            "",
            "a run with no w:lang reports none, so the caller uses its default"
        );
        assert_eq!(
            shared_language_in_range(&document, paragraph_id, 0, 18),
            "",
            "one untagged run makes the whole range unset, not partly tagged"
        );
    }

    #[test]
    fn effective_format_reflects_a_run_inside_a_pending_revision() {
        use crate::docs::model::v1::{Definitions, RunProperties};

        let paragraph_id = NodeId::from_parts(90, 1).unwrap();
        let document = Document::new(
            NodeId::from_parts(90, 9).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: paragraph_id,
                properties: ParagraphProperties::default().into(),
                inlines: vec![
                    InlineNode::Run(Run {
                        id: NodeId::from_parts(90, 2).unwrap(),
                        properties: RunProperties::default().into(),
                        text: "Plain ".to_owned(),
                    }),
                    InlineNode::Revision(Box::new(Revision {
                        id: NodeId::from_parts(90, 3).unwrap(),
                        kind: RevisionKind::Insertion,
                        author: Some("Reviewer".to_owned()),
                        date: None,
                        revision_id: Some("3".to_owned()),
                        editor_group: None,
                        inlines: vec![InlineNode::Run(Run {
                            id: NodeId::from_parts(90, 4).unwrap(),
                            properties: RunProperties {
                                bold: Some(true),
                                ..RunProperties::default()
                            }
                            .into(),
                            text: "Bold".to_owned(),
                        })],
                    })),
                ],
            })],
            Definitions::default(),
        )
        .expect("valid document");

        let inside = effective_run_properties_in_range(&document, paragraph_id, 6, 10);
        assert_eq!(inside.len(), 1, "the wrapped run is covered");
        assert!(
            format_from_effective_runs(&inside).bold(),
            "the toolbar reflects bold inside a pending suggestion"
        );

        let across = effective_run_properties_in_range(&document, paragraph_id, 0, 10);
        assert_eq!(across.len(), 2);
        assert!(!format_from_effective_runs(&across).bold());
    }

    #[test]
    fn toolbar_style_resolves_effective_paragraph_style_font_and_format() {
        use crate::docs::model::v1::{Definitions, RunProperties, Style};

        let style_id = StyleId::new(NodeId::from_parts(82, 1).unwrap());
        let paragraph_id = NodeId::from_parts(82, 2).unwrap();
        let mut definitions = Definitions::default();
        definitions.styles.insert(
            style_id,
            Style {
                kind: StyleKind::Paragraph,
                is_default: false,
                name: Some("Imported heading".to_owned()),
                aliases: None,
                based_on: None,
                next: None,
                link: None,
                hidden: false,
                ui_priority: None,
                semi_hidden: false,
                unhide_when_used: false,
                q_format: true,
                locked: false,
                paragraph: None,
                run: Some(RunProperties {
                    bold: Some(true),
                    size_half_points: Some(36),
                    font_ref: Some(FontRef::Named(FontName {
                        name: "Imported Display Face".to_owned(),
                    })),
                    ..RunProperties::default()
                }),
                table: None,
                table_row: None,
                table_cell: None,
                conditional: Vec::new(),
                custom_style: false,
            },
        );
        let document = Document::new(
            NodeId::from_parts(82, 3).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: paragraph_id,
                properties: ParagraphProperties {
                    style_ref: Some(style_id),
                    ..ParagraphProperties::default()
                }
                .into(),
                inlines: vec![InlineNode::Run(Run {
                    id: NodeId::from_parts(82, 4).unwrap(),
                    properties: RunProperties::default().into(),
                    text: "Styled".to_owned(),
                })],
            })],
            definitions,
        )
        .expect("valid style-driven document");

        let effective = effective_caret_run_properties(&document, paragraph_id, 3)
            .expect("caret inherits its paragraph style");
        let toolbar = run_style_from_effective_runs(&document, std::slice::from_ref(&effective));
        let format = format_from_effective_runs(std::slice::from_ref(&effective));
        assert_eq!(toolbar.font(), "Imported Display Face");
        assert_eq!(toolbar.size_points(), 18.0);
        assert!(format.bold(), "style-driven bold is reflected");

        let implicit = run_style_from_effective_runs(&document, &[RunProperties::default()]);
        assert_eq!(
            implicit.font(),
            "Roboto",
            "an undeclared family reflects the engine default"
        );
    }

    fn table_of(d: &WasmDocument, anchor: &str) -> NodeId {
        let nid = NodeId::from_str(anchor).expect("anchor node id");
        crate::docs::edit::locate_cell(&d.document, nid)
            .expect("anchor is in a table cell")
            .0
    }

    fn cell_paragraphs(d: &WasmDocument, table: NodeId) -> Vec<Vec<String>> {
        crate::docs::edit::find_table(&d.document, table)
            .expect("table")
            .rows
            .iter()
            .map(|row| {
                row.cells
                    .iter()
                    .map(|cell| match cell.blocks.first().expect("cell block") {
                        BlockNode::Paragraph(paragraph) => paragraph.id.to_string(),
                        _ => panic!("cell starts with a paragraph"),
                    })
                    .collect()
            })
            .collect()
    }

    fn body_paragraph(d: &WasmDocument) -> String {
        let mut nodes = Vec::new();
        collect_block_text(d.document.body(), &mut nodes);
        nodes
            .iter()
            .find(|(id, _)| !d.in_table(&id.to_string()))
            .map(|(id, _)| id.to_string())
            .expect("body paragraph outside tables")
    }

    #[test]
    fn a_second_numbered_list_is_a_new_list_and_an_adjacent_one_joins() {
        let mut d = open_document(b"Zero\nOne\nTwo\nThree\nFour").expect("open plain text");
        let ids: Vec<String> = d
            .ordered_paragraphs()
            .iter()
            .map(|(id, _)| id.to_string())
            .collect();
        assert_eq!(ids.len(), 5, "five paragraphs");
        let instance = |d: &WasmDocument, node: &str| {
            paragraph_properties(&d.document, NodeId::from_str(node).unwrap())
                .and_then(|p| p.numbering)
                .map(|n| n.instance)
        };
        d.toggle_list(&ids[0], 0, &ids[1], 0, "numbered")
            .expect("list A");
        let a = instance(&d, &ids[0]).expect("A is a list");
        let definitions_before_b = d.document.definitions().numbering.len();
        d.toggle_list(&ids[3], 0, &ids[3], 0, "numbered")
            .expect("list B");
        let b = instance(&d, &ids[3]).expect("B is a list");
        assert_ne!(
            a, b,
            "a separated numbered list is a new list, not the session's one list"
        );
        assert_eq!(
            d.document.definitions().numbering.len(),
            definitions_before_b + 1
        );
        d.toggle_list(&ids[4], 0, &ids[4], 0, "numbered")
            .expect("extend B");
        assert_eq!(
            instance(&d, &ids[4]),
            Some(b),
            "the adjacent paragraph joins the list above"
        );
        d.toggle_list(&ids[2], 0, &ids[2], 0, "numbered")
            .expect("join");
        assert_eq!(instance(&d, &ids[2]), Some(a));
        d.toggle_list(&ids[3], 0, &ids[3], 0, "numbered")
            .expect("off");
        assert_eq!(instance(&d, &ids[3]), None);
        for _ in 0..4 {
            d.undo().expect("undo");
        }
        assert_eq!(instance(&d, &ids[3]), None);
        assert_eq!(
            d.document.definitions().numbering.len(),
            definitions_before_b
        );
    }

    #[test]
    fn an_empty_aligned_paragraph_puts_the_caret_where_typing_will_land() {
        let mut d = open_document(b"Text\n\n\nMore").expect("open plain text");
        let ids: Vec<String> = d
            .ordered_paragraphs()
            .iter()
            .map(|(id, _)| id.to_string())
            .collect();
        assert_eq!(ids.len(), 4, "two empty paragraphs between two lines");
        d.set_alignment(&ids[1], 0, &ids[1], 0, "center")
            .expect("centre");
        d.set_alignment(&ids[2], 0, &ids[2], 0, "right")
            .expect("right-align");
        let x = |d: &WasmDocument, node: &str| d.caret_rect(node, 0)[1];
        let left = x(&d, &ids[0]);
        let centred = x(&d, &ids[1]);
        let right = x(&d, &ids[2]);
        assert!(
            centred > left + 2_000,
            "the centred caret ({centred}) is near the middle, not at the margin ({left})"
        );
        assert!(
            right > centred + 2_000,
            "the right-aligned caret ({right}) is at the far edge"
        );
        d.insert_text(&ids[1], 0, "M".to_owned()).expect("type");
        let typed = x(&d, &ids[1]);
        assert!(
            (typed - centred).abs() <= 200,
            "the typed character starts at {typed}, the caret was at {centred}"
        );
        let plain = open_document(b"Text\n\nMore").expect("open plain text");
        let plain_ids: Vec<String> = plain
            .ordered_paragraphs()
            .iter()
            .map(|(id, _)| id.to_string())
            .collect();
        assert_eq!(x(&plain, &plain_ids[1]), x(&plain, &plain_ids[0]));
    }

    fn body_table_ids(d: &WasmDocument) -> Vec<NodeId> {
        d.document
            .body()
            .iter()
            .filter_map(|b| match b {
                BlockNode::Table(t) => Some(t.id),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn wasm_document(document: Document) -> WasmDocument {
        let mut resources = DocumentResources::default();
        for (_, reference) in document.definitions().media.iter() {
            resources.insert(reference.part_name.clone(), b"PNGDATA".to_vec());
        }
        let shaper = ParleyShaper::new();
        let layout = paginate_document(&document, &shaper);
        let default_config = document_page_config(&document);
        let revision_ids = RevisionIdAllocator::from_document(&document);
        WasmDocument {
            editing_a_form_field: false,
            form_roles: form_roles::FormRoles::default(),
            capabilities: Capabilities::local(),
            edit_context: EditContext::Body,
            document,
            layout: BodyLayout::Whole(layout),
            markup_layout: None,
            shaper,
            resources,
            format_state: FormatState::synthetic(),
            default_config,
            edit_ids: IdGenerator::new(0xf10a7),
            log: RevisionLog::default(),
            next_transaction: 0,
            typing_history: None,
            revision_ids,
            revision: 0,
            galley_cache: GalleyCache::new(),
            stats: core::cell::RefCell::default(),
            saved_styles: BTreeMap::new(),
            bullet_list: None,
            numbered_list: None,
            checklist_unchecked: None,
            checklist_checked: None,
            active_author: None,
            paragraph_tracking: None,
            marks: FormattingMarks::default(),
            folds: FoldSet::new(),
            layout_view: LayoutView::Paged,
            reflow_table_scroll: BTreeMap::new(),
        }
    }

    fn document_with_floating_image(anchor: crate::docs::model::v1::DrawingAnchor) -> Document {
        use crate::docs::model::v1::{AnchoredDrawing, Definitions, MediaId, MediaReference};
        let media = MediaId::new(NodeId::from_parts(9, 5000).unwrap());
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId9".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        let float_id = NodeId::from_parts(9, 60).unwrap();
        Document::new(
            NodeId::from_parts(9, 1).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: NodeId::from_parts(9, 2).unwrap(),
                properties: ParagraphProperties::default().into(),
                inlines: vec![
                    InlineNode::Run(Run {
                        id: NodeId::from_parts(9, 3).unwrap(),
                        properties: RunProperties::default().into(),
                        text: "anchor paragraph".to_owned(),
                    }),
                    InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
                        hyperlink: None,
                        opacity: None,
                        id: float_id,
                        media,
                        extent: Extent {
                            width_emu: 1_828_800,
                            height_emu: 914_400,
                        },
                        anchor,
                        descr: None,
                        relative_height: None,
                        crop: None,
                        border: None,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    })),
                ],
            })],
            definitions,
        )
        .expect("valid floating-image document")
    }

    fn page_offset_anchor() -> DrawingAnchor {
        DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Page,
                position: HorizontalPosition::Offset(914_400),
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Page,
                position: VerticalPosition::Offset(914_400),
            },
            wrap: WrapMode::Square,
            wrap_text: None,
            wrap_distances: crate::docs::model::v1::WrapDistances::default(),
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        }
    }

    fn document_with_shape(stroke: Option<crate::docs::model::v1::ShapeStroke>) -> Document {
        use crate::docs::model::v1::{
            Definitions, GroupChild, GroupShape, GroupTransform, PointEmu, ShapeGeometry,
            WordprocessingGroup,
        };
        let extent = Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        };
        Document::new(
            NodeId::from_parts(9, 1).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: NodeId::from_parts(9, 2).unwrap(),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Group(Box::new(WordprocessingGroup {
                    hyperlink: None,
                    id: NodeId::from_parts(9, 3).unwrap(),
                    anchor: None,
                    relative_height: None,
                    extent,
                    transform: GroupTransform {
                        offset: PointEmu { x_emu: 0, y_emu: 0 },
                        extent,
                        child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                        child_extent: extent,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    },
                    children: vec![GroupChild::Shape(GroupShape {
                        hyperlink: None,
                        id: NodeId::from_parts(9, 4).unwrap(),
                        offset: PointEmu { x_emu: 0, y_emu: 0 },
                        extent,
                        geometry: ShapeGeometry::Rectangle,
                        preset: None,
                        adjustments: Vec::new(),
                        path: None,
                        fill: None,
                        stroke,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                        shadow: None,
                    })],
                }))],
            })],
            Definitions::default(),
        )
        .expect("valid shape document")
    }

    #[test]
    fn recolouring_an_outline_keeps_its_dash_and_line_ends() {
        use crate::docs::model::v1::{DashStyle, ShapeStroke};

        let dashed = ShapeStroke {
            color: Rgba {
                r: 0x2a,
                g: 0x4b,
                b: 0x8d,
                a: 255,
            },
            width_emu: 12_700,
            dash: Some(DashStyle::Dash),
            head_end: None,
            tail_end: None,
        };
        let mut d = wasm_document(document_with_shape(Some(dashed)));
        let shape = NodeId::from_parts(9, 4).unwrap().to_string();

        d.set_shape_outline(&shape, Some("#00ff00".to_owned()), None)
            .expect("recolour the outline");
        let after = find_shape(&d.document, NodeId::from_parts(9, 4).unwrap())
            .and_then(|s| s.stroke)
            .expect("the outline survived");
        assert_eq!(after.color.r, 0x00);
        assert_eq!(after.color.g, 0xff);
        assert_eq!(after.dash, Some(DashStyle::Dash), "the dash must survive");
        assert_eq!(after.width_emu, 12_700, "the width is inherited too");
    }

    #[test]
    fn dashes_and_arrows_restyle_an_outline_and_keep_its_colour() {
        let red = ShapeStroke {
            color: Rgba {
                r: 0xcc,
                g: 0,
                b: 0,
                a: 255,
            },
            width_emu: 25_400,
            dash: None,
            head_end: None,
            tail_end: None,
        };
        let mut d = wasm_document(document_with_shape(Some(red)));
        let id = NodeId::from_parts(9, 4).unwrap();
        let shape = id.to_string();
        let stroke = |d: &WasmDocument| find_shape(&d.document, id).and_then(|s| s.stroke);

        d.set_shape_outline_style_inner(&shape, Some("largeDashDot"), None, Some("triangle"))
            .expect("dash the outline and give it an end arrow");
        let after = stroke(&d).expect("still outlined");
        assert_eq!(after.dash, Some(DashStyle::LargeDashDot));
        assert_eq!(
            after.tail_end.map(|end| end.kind),
            Some(LineEndKind::Triangle)
        );
        assert_eq!(after.head_end, None, "the start was not asked about");
        assert_eq!(
            (after.color.r, after.width_emu),
            (0xcc, 25_400),
            "colour and weight kept"
        );

        d.set_shape_outline_style_inner(&shape, Some("solid"), Some("stealth"), Some("none"))
            .expect("solid, with a start arrow only");
        let after = stroke(&d).expect("still outlined");
        assert_eq!(after.dash, None, "solid clears the pattern");
        assert_eq!(
            after.head_end.map(|end| end.kind),
            Some(LineEndKind::Stealth)
        );
        assert_eq!(after.tail_end, None, "none clears the end");

        d.undo().expect("undo");
        assert_eq!(
            stroke(&d).and_then(|s| s.dash),
            Some(DashStyle::LargeDashDot)
        );

        assert!(
            d.set_shape_outline_style_inner(&shape, Some("wavy"), None, None)
                .is_err(),
            "an unknown token is refused, not ignored"
        );

        let mut bare = wasm_document(document_with_shape(None));
        bare.set_shape_outline_style_inner(&shape, Some("dot"), None, None)
            .expect("dot an unoutlined shape");
        let given = stroke(&bare).expect("the dash gives it an outline");
        assert_eq!((given.dash, given.width_emu), (Some(DashStyle::Dot), 9_525));
    }

    #[test]
    fn a_gradient_fill_has_two_stops_and_its_angle() {
        use crate::docs::model::v1::{GradientKind, GradientStop};
        let mut d = wasm_document(document_with_shape(None));
        let id = NodeId::from_parts(9, 4).unwrap();
        let shape = id.to_string();
        let fill = |d: &WasmDocument| find_shape(&d.document, id).and_then(|s| s.fill.clone());
        let before = fill(&d);

        d.set_shape_gradient_inner(&shape, "#3355c4", "#ffffff", Some(90.0))
            .expect("a linear gradient, top to bottom");
        let Some(Fill::Gradient { stops, kind }) = fill(&d) else {
            panic!("a gradient fill, got {:?}", fill(&d));
        };
        assert_eq!(kind, GradientKind::Linear { angle: 5_400_000 });
        assert_eq!(
            stops,
            vec![
                GradientStop {
                    position: 0,
                    color: Rgba {
                        r: 0x33,
                        g: 0x55,
                        b: 0xc4,
                        a: 255
                    },
                },
                GradientStop {
                    position: 100_000,
                    color: Rgba {
                        r: 0xff,
                        g: 0xff,
                        b: 0xff,
                        a: 255
                    },
                },
            ]
        );

        d.set_shape_gradient_inner(&shape, "#000000", "#ffffff", Some(-90.0))
            .expect("up");
        assert!(matches!(
            fill(&d),
            Some(Fill::Gradient {
                kind: GradientKind::Linear { angle: 16_200_000 },
                ..
            })
        ));
        d.set_shape_gradient_inner(&shape, "#000000", "#ffffff", None)
            .expect("from the centre");
        assert!(matches!(
            fill(&d),
            Some(Fill::Gradient {
                kind: GradientKind::Radial,
                ..
            })
        ));

        d.undo().expect("undo");
        d.undo().expect("undo");
        d.undo().expect("undo");
        assert_eq!(fill(&d), before, "three undos restore the shape's own fill");
        assert!(
            d.set_shape_gradient_inner(&shape, "blue", "#ffffff", None)
                .is_err()
        );
    }

    #[test]
    fn change_shape_swaps_the_outline_and_keeps_the_formatting() {
        use crate::docs::model::v1::ShapeGeometry;
        let red = ShapeStroke {
            color: Rgba {
                r: 0xcc,
                g: 0,
                b: 0,
                a: 255,
            },
            width_emu: 25_400,
            dash: None,
            head_end: None,
            tail_end: None,
        };
        let mut d = wasm_document(document_with_shape(Some(red)));
        let id = NodeId::from_parts(9, 4).unwrap();
        let shape = id.to_string();
        let ellipse = ShapeGeometry::from_preset_token("ellipse").expect("a modeled preset");

        d.change_shape_inner(&shape, "ellipse")
            .expect("change to an ellipse");
        let after = find_shape(&d.document, id).expect("the same shape, by id");
        assert_eq!(after.geometry, ellipse);
        assert_eq!(after.stroke, Some(red), "the outline is kept");
        assert_eq!(after.extent.width_emu, 914_400, "the size is kept");

        d.undo().expect("undo");
        assert_eq!(
            find_shape(&d.document, id).map(|s| s.geometry),
            Some(ShapeGeometry::Rectangle)
        );

        let unknown = d
            .change_shape_inner(&shape, "squiggle")
            .expect_err("not a preset");
        assert!(unknown.contains("object.change-shape-unknown"), "{unknown}");
        let paragraph = NodeId::from_parts(9, 2).unwrap().to_string();
        let not_a_shape = d
            .change_shape_inner(&paragraph, "ellipse")
            .expect_err("a paragraph has no outline shape");
        assert!(
            not_a_shape.contains("object.change-shape-not-a-shape"),
            "{not_a_shape}"
        );
    }

    #[test]
    fn a_weight_alone_outlines_an_unoutlined_shape() {
        let mut d = wasm_document(document_with_shape(None));
        let shape = NodeId::from_parts(9, 4).unwrap().to_string();

        d.set_shape_outline(&shape, None, Some(38_100.0))
            .expect("set the weight");
        let after = find_shape(&d.document, NodeId::from_parts(9, 4).unwrap())
            .and_then(|s| s.stroke)
            .expect("a weight gives the shape an outline");
        assert_eq!(after.width_emu, 38_100);

        d.set_shape_outline(&shape, None, None).expect("clear it");
        assert!(
            find_shape(&d.document, NodeId::from_parts(9, 4).unwrap())
                .and_then(|s| s.stroke)
                .is_none()
        );
    }

    #[test]
    fn group_of_one_routes_root_commands_and_subject_formatting() {
        let mut document = document_with_shape(None);
        let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
            panic!("shape fixture paragraph");
        };
        let InlineNode::Group(group) = &mut paragraph.inlines[0] else {
            panic!("shape fixture group");
        };
        let root = group.id;
        let GroupChild::Shape(child) = &group.children[0] else {
            panic!("shape fixture child");
        };
        let subject = child.id;
        group.anchor = Some(page_offset_anchor());
        group.relative_height = Some(1);

        let mut d = wasm_document(document);
        let shape = d
            .object_boxes()
            .into_iter()
            .find(|object| object.kind == "shape")
            .expect("placed group-child shape");
        assert_eq!(shape.root, root);
        assert_eq!(shape.subject, subject);
        assert_eq!(shape.path, vec![0]);
        assert!(shape.anchored, "the reference root owns the anchor");
        assert_eq!(
            shape.capabilities,
            ObjectCapabilities {
                can_resize: true,
                resize_handles: FLOAT_RESIZE_HANDLES,
                can_rotate: true,
                can_move: true,
                can_wrap: true,
                can_delete: true,
                can_fill: true,
                can_stroke: true,
                ..ObjectCapabilities::empty()
            }
        );
        assert_eq!(d.object_handles(&subject.to_string()).len(), 9 * 4);

        let cx = shape.rect.origin.x.raw() + shape.rect.size.width.raw() / 2;
        let cy = shape.rect.origin.y.raw() + shape.rect.size.height.raw() / 2;
        let hit = d
            .object_at(shape.page, cx, cy)
            .expect("hit the group-child shape");
        assert_eq!(hit.surface(), "body");
        assert_eq!(hit.root(), root.to_string());
        assert_eq!(hit.subject(), subject.to_string());
        assert_eq!(hit.node(), subject.to_string(), "node aliases subject");
        assert_eq!(hit.path(), vec![0]);
        assert!(hit.can_fill());
        assert!(hit.can_stroke());
        assert!(hit.can_resize());
        assert!(hit.can_move());
        assert!(hit.can_wrap());
        assert!(hit.can_delete());
        assert!(!hit.can_alt_text());
        assert!(!hit.can_crop());

        let order: Vec<ObjectOrderEntryJson> =
            serde_json::from_str(&d.object_order()).expect("object order JSON");
        let entry = order
            .iter()
            .find(|entry| entry.subject == subject.to_string())
            .expect("shape order entry");
        assert_eq!(entry.surface, "body");
        assert_eq!(entry.node, subject.to_string());
        assert_eq!(entry.root, root.to_string());
        assert_eq!(entry.path, vec![0]);
        assert!(entry.can_fill && entry.can_stroke);
        assert!(entry.can_move && entry.can_wrap && entry.can_delete);
        assert!(entry.can_resize);
        assert!(!entry.can_alt_text && !entry.can_crop);

        let before_rect = d.object_rect(&subject.to_string());
        let before_geometry = object_group(d.document.body(), root)
            .map(|group| (group.extent, group.transform, group.anchor.clone()))
            .expect("group geometry");
        let final_rect = [
            before_rect[1] - 240,
            before_rect[2] - 120,
            before_rect[3] + 240,
            before_rect[4] + 120,
        ];
        d.resize_object(
            &root.to_string(),
            f64::from(final_rect[0]) * EMU_PER_TWIP,
            f64::from(final_rect[1]) * EMU_PER_TWIP,
            f64::from(final_rect[2]) * EMU_PER_TWIP,
            f64::from(final_rect[3]) * EMU_PER_TWIP,
        )
        .expect("resize the group root");
        let resized = d.object_rect(&subject.to_string());
        assert!((resized[1] - final_rect[0]).abs() <= 1);
        assert!((resized[2] - final_rect[1]).abs() <= 1);
        assert!((resized[3] - final_rect[2]).abs() <= 1);
        assert!((resized[4] - final_rect[3]).abs() <= 1);
        assert!((resized[1] + resized[3] - before_rect[1] - before_rect[3]).abs() <= 1);
        assert!((resized[2] + resized[4] - before_rect[2] - before_rect[4]).abs() <= 1);
        d.undo().expect("undo the group resize");
        assert_eq!(d.object_rect(&subject.to_string()), before_rect);
        let restored_geometry = object_group(d.document.body(), root)
            .map(|group| (group.extent, group.transform, group.anchor.clone()))
            .expect("restored group geometry");
        assert_eq!(restored_geometry, before_geometry);
        d.resize_object(
            &root.to_string(),
            f64::from(final_rect[0]) * EMU_PER_TWIP,
            f64::from(final_rect[1]) * EMU_PER_TWIP,
            f64::from(final_rect[2]) * EMU_PER_TWIP,
            f64::from(final_rect[3]) * EMU_PER_TWIP,
        )
        .expect("re-resize for export");
        let exported = d.export_docx().expect("export resized group");
        let reopened = open_document(&exported).expect("reopen resized group");
        let reopened_shape = reopened
            .object_boxes()
            .into_iter()
            .find(|object| object.kind == "shape")
            .expect("resized group shape survives export");
        assert!((reopened_shape.rect.size.width.raw() - final_rect[2]).abs() <= 1);
        assert!((reopened_shape.rect.size.height.raw() - final_rect[3]).abs() <= 1);
        d.undo().expect("restore after export proof");

        let before_rect = d.object_rect(&subject.to_string());
        d.set_object_anchor_position(&root.to_string(), 3_000_000.0, 2_000_000.0)
            .expect("move the group root");
        assert_ne!(d.object_rect(&subject.to_string()), before_rect);
        d.undo().expect("undo the group move");
        assert_eq!(d.object_rect(&subject.to_string()), before_rect);

        assert_eq!(d.object_wrap(&root.to_string()), "square");
        d.set_object_wrap(&root.to_string(), "behind")
            .expect("wrap the group root behind text");
        assert_eq!(d.object_wrap(&root.to_string()), "behind");
        d.undo().expect("undo the group wrap");
        assert_eq!(d.object_wrap(&root.to_string()), "square");

        d.delete_object(&root.to_string())
            .expect("delete the complete group");
        assert!(d.object_boxes().is_empty());
        d.undo().expect("undo the group delete");
        let restored = d
            .object_boxes()
            .into_iter()
            .find(|object| object.subject == subject)
            .expect("the complete object reference is restored");
        assert_eq!(restored.root, root);
        assert_eq!(restored.path, vec![0]);
    }

    #[test]
    fn multi_child_group_is_selected_as_one_root_object() {
        let mut document = document_with_shape(None);
        let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
            panic!("shape fixture paragraph");
        };
        let InlineNode::Group(group) = &mut paragraph.inlines[0] else {
            panic!("shape fixture group");
        };
        let root = group.id;
        group.anchor = Some(page_offset_anchor());
        group.relative_height = Some(1);
        let GroupChild::Shape(first) = &group.children[0] else {
            panic!("shape fixture child");
        };
        let mut second = first.clone();
        second.id = NodeId::from_parts(9, 5).unwrap();
        second.offset.x_emu = 457_200;
        group.children.push(GroupChild::Shape(second));

        let d = wasm_document(document);
        let boxes = d.object_boxes();
        assert_eq!(
            boxes.len(),
            1,
            "children are not exposed as competing selections"
        );
        let selected = &boxes[0];
        assert_eq!(selected.kind, "group");
        assert_eq!(selected.root, root);
        assert_eq!(selected.subject, root);
        assert!(selected.path.is_empty());
        assert!(selected.anchored);
        assert_eq!(
            selected.capabilities,
            ObjectCapabilities::group_root(ObjectFrame {
                handles: FLOAT_RESIZE_HANDLES,
                rotation_60k: 0,
                can_rotate: false,
            })
        );
        assert!(selected.rect.size.width.raw() > 1_440);

        let cx = selected.rect.origin.x.raw() + selected.rect.size.width.raw() / 2;
        let cy = selected.rect.origin.y.raw() + selected.rect.size.height.raw() / 2;
        let hit = d
            .object_at(selected.page, cx, cy)
            .expect("hit the group union rectangle");
        assert_eq!(hit.root(), root.to_string());
        assert_eq!(hit.subject(), root.to_string());
        assert!(hit.path().is_empty());
        assert_eq!(hit.kind(), "group");
        assert!(hit.can_move() && hit.can_wrap() && hit.can_delete());
        assert!(hit.can_resize());
        assert!(!hit.can_fill() && !hit.can_stroke());

        let children = d.object_boxes_including_group_children();
        assert_eq!(children.len(), 2);
        assert_eq!(children[0].root, root);
        assert_eq!(children[0].path, vec![0]);
        assert_eq!(children[1].path, vec![1]);
        let child_x = children[1].rect.origin.x.raw() + children[1].rect.size.width.raw() / 2;
        let child_y = children[1].rect.origin.y.raw() + children[1].rect.size.height.raw() / 2;
        let descendant = d
            .object_descendant_at(&root.to_string(), children[1].page, child_x, child_y)
            .expect("explicit descent resolves the painted child");
        assert_eq!(descendant.root(), root.to_string());
        assert_eq!(
            descendant.subject(),
            NodeId::from_parts(9, 5).unwrap().to_string()
        );
        assert_eq!(descendant.path(), vec![1]);
        assert_eq!(descendant.kind(), "shape");
        assert!(descendant.can_fill() && descendant.can_stroke());
        assert_eq!(
            d.object_rect(&descendant.subject()),
            flat_rect(children[1].page, children[1].rect)
        );

        let descendants: Vec<ObjectOrderEntryJson> =
            serde_json::from_str(&d.object_descendants(&root.to_string()))
                .expect("descendant order JSON");
        assert_eq!(descendants.len(), 2);
        assert_eq!(descendants[0].path, vec![0]);
        assert_eq!(descendants[1].path, vec![1]);
    }

    #[test]
    fn rotated_group_resize_fails_closed_without_handles() {
        let mut document = document_with_shape(None);
        let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
            panic!("shape fixture paragraph");
        };
        let InlineNode::Group(group) = &mut paragraph.inlines[0] else {
            panic!("shape fixture group");
        };
        let root = group.id;
        group.anchor = Some(page_offset_anchor());
        group.transform.rotation = Some(60_000);

        let d = wasm_document(document);
        let selected = d
            .object_boxes()
            .into_iter()
            .find(|object| object.root == root)
            .expect("rotated group remains selectable");
        assert!(!selected.capabilities.can_resize);
        let handles = d.object_handles(&selected.subject.to_string());
        assert_eq!(
            handles.chunks_exact(4).map(|h| h[3]).collect::<Vec<_>>(),
            vec![ROTATE_HANDLE_KIND],
            "an unresizable group leaves only the rotation grip, not eight dead ones"
        );
    }

    #[test]
    fn floating_object_selection_move_wrap_resize_and_round_trip() {
        let mut d = wasm_document(document_with_floating_image(page_offset_anchor()));

        let float = d
            .object_boxes()
            .into_iter()
            .find(|b| b.anchored)
            .expect("a floating object");
        let node = float.subject.to_string();
        assert_eq!(float.kind, "image");
        let cx = float.rect.origin.x.raw() + float.rect.size.width.raw() / 2;
        let cy = float.rect.origin.y.raw() + float.rect.size.height.raw() / 2;
        let hit = d.object_at(float.page, cx, cy).expect("hit the float");
        assert_eq!(hit.subject, node);
        assert!(hit.anchored, "objectAt reports it as anchored/movable");
        assert!(hit.can_resize());
        assert!(hit.can_move());
        assert!(hit.can_wrap());
        assert!(hit.can_delete());
        assert!(hit.can_alt_text());
        assert!(hit.can_crop());

        let before_rect = d.object_rect(&node);
        d.set_object_anchor_position(&node, 3_000_000.0, 2_000_000.0)
            .expect("move the float");
        let moved_rect = d.object_rect(&node);
        assert_ne!(moved_rect, before_rect, "the placed rect moved");
        d.undo().expect("undo the move");
        assert_eq!(d.object_rect(&node), before_rect, "undo restores position");

        assert_eq!(d.object_wrap(&node), "square");
        d.set_object_wrap(&node, "behind")
            .expect("re-wrap behind text");
        assert_eq!(d.object_wrap(&node), "behind");

        let before_resize = d.object_rect(&node);
        let before_anchor = object_anchor(d.document.body(), float.subject).expect("float anchor");
        let final_left = before_resize[1] - 300;
        let final_width = before_resize[3] + 300;
        d.resize_object(
            &node,
            f64::from(final_left) * EMU_PER_TWIP,
            f64::from(before_resize[2]) * EMU_PER_TWIP,
            f64::from(final_width) * EMU_PER_TWIP,
            f64::from(before_resize[4]) * EMU_PER_TWIP,
        )
        .expect("resize the float from the west");
        let resized = d.object_rect(&node);
        assert!((resized[1] - final_left).abs() <= 1);
        assert!((resized[1] + resized[3] - before_resize[1] - before_resize[3]).abs() <= 1);
        let resized_extent = d.object_extent(&node);
        d.undo().expect("undo extent plus anchor");
        assert_eq!(d.object_rect(&node), before_resize);
        assert_eq!(
            object_anchor(d.document.body(), float.subject),
            Some(before_anchor)
        );
        d.resize_object(
            &node,
            f64::from(final_left) * EMU_PER_TWIP,
            f64::from(before_resize[2]) * EMU_PER_TWIP,
            f64::from(final_width) * EMU_PER_TWIP,
            f64::from(before_resize[4]) * EMU_PER_TWIP,
        )
        .expect("re-resize for round trip");

        d.set_object_anchor_position(&node, 3_500_000.0, 2_500_000.0)
            .expect("re-move for round trip");
        let bytes = d.export_docx().expect("export the floating document");
        let reopened = open_document(&bytes).expect("reopen the floating document");
        let reopened_float = reopened
            .object_boxes()
            .into_iter()
            .find(|b| b.anchored)
            .expect("the float survives the round trip")
            .subject
            .to_string();
        assert_eq!(reopened.object_wrap(&reopened_float), "behind");
        assert_eq!(
            reopened.object_extent(&reopened_float),
            resized_extent,
            "the resized extent round-trips"
        );
    }

    fn folded_report(fill: usize) -> WasmDocument {
        use crate::docs::model::v1::Definitions;

        const LINE: &str = "The quick brown fox jumps over the lazy dog and keeps running. ";
        let mut next = 100_u64;
        let mut id = || {
            next += 1;
            NodeId::from_parts(0x_f0_1d, next).expect("non-zero")
        };
        let paragraph = |id: NodeId, run_id: NodeId, level: Option<u8>, text: &str| {
            BlockNode::Paragraph(Paragraph {
                id,
                properties: ParagraphProperties {
                    outline_level: level.map(|level| level - 1),
                    ..ParagraphProperties::default()
                }
                .into(),
                inlines: vec![InlineNode::Run(Run {
                    id: run_id,
                    properties: RunProperties::default().into(),
                    text: text.to_owned(),
                })],
            })
        };
        let mut body = Vec::new();
        let alpha = id();
        body.push(paragraph(alpha, id(), Some(1), "Alpha"));
        for _ in 0..fill {
            let node = id();
            body.push(paragraph(node, id(), None, &LINE.repeat(3)));
        }
        let omega = id();
        body.push(paragraph(omega, id(), Some(1), "Omega"));
        let tail = id();
        body.push(paragraph(tail, id(), None, "after the second heading"));

        let document = Document::new(
            NodeId::from_parts(0x_f0_1d, 1).expect("non-zero"),
            body,
            Definitions::default(),
        )
        .expect("a well-formed synthetic report");
        let shaper = ParleyShaper::new();
        let layout = paginate_document(&document, &shaper);
        let default_config = document_page_config(&document);
        let revision_ids = RevisionIdAllocator::from_document(&document);
        WasmDocument {
            editing_a_form_field: false,
            form_roles: form_roles::FormRoles::default(),
            capabilities: Capabilities::local(),
            edit_context: EditContext::Body,
            document,
            layout: BodyLayout::Whole(layout),
            markup_layout: None,
            shaper,
            resources: DocumentResources::default(),
            format_state: FormatState::synthetic(),
            default_config,
            edit_ids: IdGenerator::new(0x5e),
            log: RevisionLog::default(),
            next_transaction: 0,
            typing_history: None,
            revision_ids,
            revision: 0,
            galley_cache: GalleyCache::new(),
            stats: core::cell::RefCell::default(),
            saved_styles: BTreeMap::new(),
            bullet_list: None,
            numbered_list: None,
            checklist_unchecked: None,
            checklist_checked: None,
            active_author: None,
            paragraph_tracking: None,
            marks: FormattingMarks::default(),
            folds: FoldSet::new(),
            layout_view: LayoutView::Paged,
            reflow_table_scroll: BTreeMap::new(),
        }
    }

    #[test]
    fn folding_through_the_facade_drops_pages_and_unfolding_restores_them() {
        let mut d = folded_report(40);
        let before = d.page_count();
        assert!(
            before >= 3,
            "the fixture must be long enough for pages to be lost: {before}",
        );
        let node = first_heading_node(&d);

        let state = d.set_fold_inner(&node, true).expect("fold the heading");
        let state: serde_json::Value = serde_json::from_str(&state).expect("json");
        assert_eq!(
            state["folded"].as_array().map(Vec::len),
            Some(1),
            "exactly the heading that was folded: {state}",
        );
        let folded_pages = d.page_count();
        assert!(
            folded_pages < before,
            "folding the title must drop pages: {folded_pages} folded against {before}",
        );
        assert!(
            d.document_outline().iter().any(|row| {
                let parts: Vec<&str> = row.splitn(4, '\t').collect();
                parts.get(1) == Some(&node.as_str()) && parts.get(2) == Some(&"1")
            }),
            "the outline reports the live fold state",
        );

        d.fold_to_level_inner(0).expect("unfold");
        assert_eq!(
            d.page_count(),
            before,
            "unfolding restores exactly the layout the document opened with",
        );
    }

    #[test]
    fn a_fold_is_a_view_and_not_an_edit() {
        let mut d = folded_report(6);
        let revision_before = d.revision;
        let document_revision_before = d.log.head();
        let node = first_heading_node(&d);
        d.set_fold_inner(&node, true).expect("fold");
        assert!(
            d.revision > revision_before,
            "the VIEW epoch moves, so the host re-rasters",
        );
        assert_eq!(
            d.log.head(),
            document_revision_before,
            "the DOCUMENT revision does not: a fold writes nothing",
        );
    }

    #[test]
    fn only_a_heading_can_be_folded() {
        let mut d = folded_report(3);
        let headings: Vec<String> = d
            .document_outline()
            .iter()
            .filter_map(|row| row.split('\t').nth(1).map(str::to_owned))
            .collect();
        let mut nodes = Vec::new();
        collect_block_text(d.document.body(), &mut nodes);
        let body = nodes
            .iter()
            .map(|(id, _)| id.to_string())
            .find(|id| !headings.contains(id))
            .expect("a non-heading paragraph");
        let error = d.set_fold_inner(&body, true).expect_err("must refuse");
        assert!(
            error.contains("only a heading can be folded"),
            "the refusal says what is wrong: {error}",
        );
        assert!(
            d.set_fold_inner("not-a-node-id", true)
                .expect_err("must refuse")
                .contains("not a node id"),
            "and so does a malformed id",
        );
    }

    #[test]
    fn the_accessibility_mirror_is_filtered_by_the_same_fold_set() {
        let mut d = folded_report(6);
        let unfolded: serde_json::Value =
            serde_json::from_str(&d.accessibility_tree_window(0, 600)).expect("json");
        let unfolded_blocks = unfolded["blocks"].as_array().expect("blocks").len();
        let nodes = unfolded["nodes"].as_array().expect("nodes");
        assert_eq!(
            nodes.len(),
            unfolded_blocks,
            "every projected node names the top-level block that produced it",
        );
        let total = unfolded["total"].as_u64().expect("total");

        let node = first_heading_node(&d);
        d.set_fold_inner(&node, true).expect("fold");
        let folded: serde_json::Value =
            serde_json::from_str(&d.accessibility_tree_window(0, 600)).expect("json");
        let folded_blocks = folded["blocks"].as_array().expect("blocks").len();
        assert!(
            folded_blocks < unfolded_blocks,
            "the folded range must leave the mirror: {folded_blocks} folded against \
             {unfolded_blocks} unfolded",
        );
        assert_eq!(
            folded["total"].as_u64(),
            Some(total),
            "`total` stays the DOCUMENT's block count, so a window a host asks \
             for means the same thing folded or not",
        );
        assert_eq!(
            folded["nodes"].as_array().map(Vec::len),
            Some(folded_blocks),
            "and the parallel id array stays in step with the filtered blocks",
        );
        assert!(
            folded["nodes"]
                .as_array()
                .expect("nodes")
                .iter()
                .any(|id| id.as_str() == Some(node.as_str())),
            "the collapsed heading itself stays readable",
        );
    }

    fn first_heading_node(d: &WasmDocument) -> String {
        d.document_outline()
            .first()
            .and_then(|row| row.split('\t').nth(1).map(str::to_owned))
            .expect("the corpus document has a heading")
    }

    fn toc_row_handle(page_number: InlineNode) -> (WasmDocument, NodeId, NodeId) {
        use crate::docs::model::v1::{Bookmark, BookmarkStart, Definitions, Hyperlink, Run, Tab};

        let document_id = NodeId::from_parts(90, 1).unwrap();
        let source_id = NodeId::from_parts(90, 2).unwrap();
        let target_id = NodeId::from_parts(90, 3).unwrap();
        let bookmark_id = BookmarkId::new(NodeId::from_parts(90, 4).unwrap());
        let mut definitions = Definitions::default();
        definitions.bookmarks.insert(
            bookmark_id,
            Bookmark {
                name: "_Toc1".to_owned(),
            },
        );
        let document = Document::new(
            document_id,
            vec![
                BlockNode::Paragraph(Paragraph {
                    id: source_id,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![InlineNode::Hyperlink(Box::new(Hyperlink {
                        id: NodeId::from_parts(90, 5).unwrap(),
                        target: HyperlinkTarget::Internal(InternalTarget {
                            anchor: "_Toc1".to_owned(),
                        }),
                        tooltip: None,
                        inlines: vec![
                            InlineNode::Run(Run {
                                id: NodeId::from_parts(90, 6).unwrap(),
                                properties: Default::default(),
                                text: "Tables".to_owned(),
                            }),
                            InlineNode::Tab(Tab {
                                id: NodeId::from_parts(90, 7).unwrap(),
                            }),
                            page_number,
                        ],
                        history: false,
                    }))],
                }),
                BlockNode::Paragraph(Paragraph {
                    id: target_id,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![
                        InlineNode::BookmarkStart(BookmarkStart {
                            id: NodeId::from_parts(90, 9).unwrap(),
                            bookmark: bookmark_id,
                        }),
                        InlineNode::Run(Run {
                            id: NodeId::from_parts(90, 10).unwrap(),
                            properties: Default::default(),
                            text: "Tables heading".to_owned(),
                        }),
                    ],
                }),
            ],
            definitions,
        )
        .expect("valid TOC-like document");

        let shaper = ParleyShaper::new();
        let layout = paginate_document(&document, &shaper);
        let default_config = document_page_config(&document);
        let revision_ids = RevisionIdAllocator::from_document(&document);
        let handle = WasmDocument {
            editing_a_form_field: false,
            form_roles: form_roles::FormRoles::default(),
            capabilities: Capabilities::local(),
            edit_context: EditContext::Body,
            document,
            layout: BodyLayout::Whole(layout),
            markup_layout: None,
            shaper,
            resources: DocumentResources::default(),
            format_state: FormatState::synthetic(),
            default_config,
            edit_ids: IdGenerator::new(0x5a),
            log: RevisionLog::default(),
            next_transaction: 0,
            typing_history: None,
            revision_ids,
            revision: 0,
            galley_cache: GalleyCache::new(),
            stats: core::cell::RefCell::default(),
            saved_styles: BTreeMap::new(),
            bullet_list: None,
            numbered_list: None,
            checklist_unchecked: None,
            checklist_checked: None,
            active_author: None,
            paragraph_tracking: None,
            marks: FormattingMarks::default(),
            folds: FoldSet::new(),
            layout_view: LayoutView::Paged,
            reflow_table_scroll: BTreeMap::new(),
        };
        (handle, source_id, target_id)
    }

    fn assert_toc_row_is_clickable(handle: &WasmDocument, source_id: NodeId, target_id: NodeId) {
        let paragraph =
            find_paragraph(handle.document.body(), source_id).expect("source paragraph");
        let links = paragraph_links(&NoteAnchorLengths::of(&handle.document), paragraph);
        assert_eq!(links.len(), 1);
        assert_eq!(
            links[0].range,
            ModelRange::new(ModelPos::new(source_id, 0), ModelPos::new(source_id, 8)),
            "a tab is one position in every space, so the link covers \
             the page number to its last digit"
        );
        let rects = LayoutSnapshot::new(handle.layout.resident()).selection_rects(links[0].range);
        let (page, rect) = rects.first().copied().expect("linked TOC row geometry");
        let point = Point::new(
            rect.origin.x + Twip(rect.size.width.raw() / 2),
            rect.origin.y + Twip(rect.size.height.raw() / 2),
        );
        let hit = handle
            .link_at(page, point.x.raw(), point.y.raw())
            .expect("painted tabbed TOC row is clickable");
        assert_eq!(hit.kind(), "internal");
        assert_eq!(hit.anchor(), "_Toc1");
        assert_eq!(hit.target_node(), target_id.to_string());
        assert!(hit.target_page() > 0);
    }

    #[test]
    fn tabbed_toc_link_uses_layout_offset_space_and_is_clickable() {
        use crate::docs::model::v1::Run;

        let (handle, source_id, target_id) = toc_row_handle(InlineNode::Run(Run {
            id: NodeId::from_parts(90, 8).unwrap(),
            properties: Default::default(),
            text: "3".to_owned(),
        }));
        assert_toc_row_is_clickable(&handle, source_id, target_id);
    }

    #[test]
    fn a_toc_row_whose_page_number_is_a_pageref_field_is_still_one_clickable_link() {
        use crate::docs::model::v1::{Field, FieldKind, Run};

        let field = InlineNode::Field(Box::new(Field {
            id: NodeId::from_parts(90, 8).unwrap(),
            instruction: " PAGEREF _Toc1 \\h ".to_owned(),
            kind: FieldKind::PageRef {
                bookmark: "_Toc1".to_owned(),
            },
            inlines: vec![InlineNode::Run(Run {
                id: NodeId::from_parts(90, 11).unwrap(),
                properties: Default::default(),
                text: "3".to_owned(),
            })],
            form: None,
            update: Default::default(),
        }));
        let (handle, source_id, target_id) = toc_row_handle(field);
        assert_toc_row_is_clickable(&handle, source_id, target_id);
    }

    fn wn(counter: u64) -> NodeId {
        NodeId::from_parts(90, counter).unwrap()
    }

    fn wrun(id: u64, text: &str) -> InlineNode {
        InlineNode::Run(Run {
            id: wn(id),
            properties: RunProperties::default().into(),
            text: text.to_owned(),
        })
    }

    fn suggestion_paragraph(author: Option<&str>, grouped: bool) -> (NodeId, Vec<BlockNode>) {
        let node = wn(1);
        let group = grouped.then(|| RevisionGroup {
            id: wn(9),
            kind: RevisionGroupKind::Typing,
        });
        let blocks = vec![BlockNode::Paragraph(Paragraph {
            id: node,
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                wrun(2, "AB"),
                InlineNode::Revision(Box::new(Revision {
                    id: wn(3),
                    kind: RevisionKind::Insertion,
                    author: author.map(str::to_owned),
                    date: None,
                    revision_id: Some("1".to_owned()),
                    editor_group: group,
                    inlines: vec![wrun(4, "CD")],
                })),
                wrun(5, "EF"),
            ],
        })];
        (node, blocks)
    }

    fn only_revision_text(blocks: &[BlockNode]) -> Option<String> {
        let BlockNode::Paragraph(p) = &blocks[0] else {
            return None;
        };
        let revs: Vec<&Revision> = p
            .inlines
            .iter()
            .filter_map(|i| match i {
                InlineNode::Revision(r) => Some(r.as_ref()),
                _ => None,
            })
            .collect();
        if revs.len() != 1 {
            return None;
        }
        Some(
            revs[0]
                .inlines
                .iter()
                .filter_map(|i| match i {
                    InlineNode::Run(r) => Some(r.text.clone()),
                    _ => None,
                })
                .collect(),
        )
    }

    #[test]
    fn interior_typing_extends_the_authors_own_suggestion() {
        let (node, mut blocks) = suggestion_paragraph(Some("Me"), true);
        let addition = vec![wrun(20, "X")];
        let mut ids = IdGenerator::new(100);

        let group = extend_authored_insertion_interior(
            &NoteAnchorLengths::default(),
            &mut blocks,
            node,
            3,
            &addition,
            Some("Me"),
            &mut ids,
        );

        assert_eq!(
            group,
            Some(RevisionGroup {
                id: wn(9),
                kind: RevisionGroupKind::Typing
            })
        );
        assert_eq!(
            only_revision_text(&blocks).as_deref(),
            Some("CXD"),
            "the typed text joined the same suggestion, still one revision"
        );
    }

    #[test]
    fn interior_typing_ignores_a_boundary_offset() {
        let (node, mut blocks) = suggestion_paragraph(Some("Me"), true);
        let addition = vec![wrun(20, "X")];
        let mut ids = IdGenerator::new(100);

        assert_eq!(
            extend_authored_insertion_interior(
                &NoteAnchorLengths::default(),
                &mut blocks,
                node,
                2,
                &addition,
                Some("Me"),
                &mut ids
            ),
            None
        );
        assert_eq!(
            extend_authored_insertion_interior(
                &NoteAnchorLengths::default(),
                &mut blocks,
                node,
                4,
                &addition,
                Some("Me"),
                &mut ids
            ),
            None
        );
    }

    #[test]
    fn interior_typing_will_not_touch_another_authors_suggestion() {
        let (node, mut blocks) = suggestion_paragraph(Some("Alice"), true);
        let addition = vec![wrun(20, "X")];
        let mut ids = IdGenerator::new(100);

        assert_eq!(
            extend_authored_insertion_interior(
                &NoteAnchorLengths::default(),
                &mut blocks,
                node,
                3,
                &addition,
                Some("Bob"),
                &mut ids
            ),
            None
        );
        assert_eq!(
            only_revision_text(&blocks).as_deref(),
            Some("CD"),
            "unchanged"
        );
    }

    fn paragraph_run_text(blocks: &[BlockNode]) -> String {
        let BlockNode::Paragraph(p) = &blocks[0] else {
            return String::new();
        };
        p.inlines
            .iter()
            .filter_map(|i| match i {
                InlineNode::Run(r) => Some(r.text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn strip_removes_the_authors_own_insertion_from_a_mixed_range() {
        let (node, mut blocks) = suggestion_paragraph(Some("Me"), true);
        let removed = strip_authored_insertions_in_range(
            &NoteAnchorLengths::default(),
            &mut blocks,
            node,
            1,
            5,
            Some("Me"),
        );
        assert_eq!(removed, Some(2));
        assert_eq!(only_revision_text(&blocks), None, "the suggestion is gone");
        assert_eq!(
            paragraph_run_text(&blocks),
            "ABEF",
            "accepted text is untouched and coalesced"
        );
    }

    #[test]
    fn strip_removes_only_the_covered_part_of_a_straddling_insertion() {
        let (node, mut blocks) = suggestion_paragraph(Some("Me"), true);
        let removed = strip_authored_insertions_in_range(
            &NoteAnchorLengths::default(),
            &mut blocks,
            node,
            3,
            6,
            Some("Me"),
        );
        assert_eq!(removed, Some(1));
        assert_eq!(
            only_revision_text(&blocks).as_deref(),
            Some("C"),
            "insertion kept its uncovered half"
        );
    }

    #[test]
    fn strip_defers_when_the_range_is_only_accepted_text() {
        let node = wn(1);
        let mut blocks = vec![BlockNode::Paragraph(Paragraph {
            id: node,
            properties: ParagraphProperties::default().into(),
            inlines: vec![wrun(2, "ABCDEF")],
        })];
        assert_eq!(
            strip_authored_insertions_in_range(
                &NoteAnchorLengths::default(),
                &mut blocks,
                node,
                1,
                5,
                Some("Me")
            ),
            None,
            "no own insertion — plain deletion path handles it"
        );
    }

    #[test]
    fn strip_defers_on_another_authors_insertion() {
        let (node, mut blocks) = suggestion_paragraph(Some("Alice"), true);
        assert_eq!(
            strip_authored_insertions_in_range(
                &NoteAnchorLengths::default(),
                &mut blocks,
                node,
                1,
                5,
                Some("Bob")
            ),
            None,
            "never silently discards another author's suggestion"
        );
        assert_eq!(
            only_revision_text(&blocks).as_deref(),
            Some("CD"),
            "unchanged"
        );
    }

    #[test]
    fn accept_all_decides_revisions_outside_the_body() {
        use crate::docs::model::v1::{
            Definitions, HeaderFooter, ParagraphProperties, Revision, RevisionKind, Run,
            RunProperties,
        };

        let header_id = HeaderFooterId::new(NodeId::from_parts(93, 1).unwrap());
        let header_para = NodeId::from_parts(93, 2).unwrap();
        let mut definitions = Definitions::default();
        definitions.headers.insert(
            header_id,
            HeaderFooter {
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: header_para,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![InlineNode::Revision(Box::new(Revision {
                        id: NodeId::from_parts(93, 3).unwrap(),
                        kind: RevisionKind::Insertion,
                        author: Some("Ada".to_owned()),
                        date: Some("2026-07-31T00:00:00Z".to_owned()),
                        revision_id: Some("1".to_owned()),
                        editor_group: None,
                        inlines: vec![InlineNode::Run(Run {
                            id: NodeId::from_parts(93, 4).unwrap(),
                            properties: RunProperties::default().into(),
                            text: "inserted in the header".to_owned(),
                        })],
                    }))],
                })],
            },
        );
        let body = vec![BlockNode::Paragraph(Paragraph {
            id: NodeId::from_parts(93, 10).unwrap(),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::Run(Run {
                id: NodeId::from_parts(93, 11).unwrap(),
                properties: RunProperties::default().into(),
                text: "body".to_owned(),
            })],
        })];
        let document = Document::new(NodeId::from_parts(93, 0).unwrap(), body, definitions)
            .expect("valid document");
        let mut d = wasm_document(document);

        d.decide_all_revisions(true)
            .expect("accept all succeeds with a header revision");

        let header = d
            .document
            .definitions()
            .headers
            .get(&header_id)
            .expect("the header survives");
        let BlockNode::Paragraph(paragraph) = &header.blocks[0] else {
            panic!("expected the header paragraph");
        };
        assert!(
            !paragraph
                .inlines
                .iter()
                .any(|inline| matches!(inline, InlineNode::Revision(_))),
            "the header's tracked insertion must be decided, not left behind: {:?}",
            paragraph.inlines
        );
        assert_eq!(
            node_plain_text(&paragraph.inlines),
            "inserted in the header"
        );
        d.document.validate().expect("the document stays valid");
    }

    #[test]
    fn every_highlight_name_parses_back_to_itself() {
        use crate::docs::model::v1::HighlightColor as H;
        for colour in [
            H::None,
            H::Black,
            H::Blue,
            H::Cyan,
            H::DarkBlue,
            H::DarkCyan,
            H::DarkGray,
            H::DarkGreen,
            H::DarkMagenta,
            H::DarkRed,
            H::DarkYellow,
            H::Green,
            H::LightGray,
            H::Magenta,
            H::Red,
            H::White,
            H::Yellow,
        ] {
            let name = highlight_name(colour);
            assert_eq!(
                parse_highlight(&name),
                colour,
                "{name:?} did not survive name -> parse"
            );
        }

        assert_eq!(parse_highlight("chartreuse"), H::None);
    }

    #[test]
    fn a_non_finite_extent_is_refused_rather_than_collapsed() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                checked_emu(bad, 1, MAX_EMU),
                Err(EmuError::NotFinite),
                "{bad} is not a measurement"
            );
        }

        #[allow(clippy::cast_possible_truncation)]
        let collapsed = (f64::NAN.round() as i64).clamp(1, MAX_EMU);
        assert_eq!(collapsed, 1);

        assert_eq!(checked_emu(0.0, 1, MAX_EMU), Err(EmuError::OutOfBounds));
        assert_eq!(
            checked_emu((MAX_EMU as f64) + 1.0, 1, MAX_EMU),
            Err(EmuError::OutOfBounds)
        );
        assert_eq!(checked_emu(100_000.4, 1, MAX_EMU), Ok(100_000));
    }

    #[test]
    fn a_multibyte_colour_string_is_rejected_rather_than_trapping() {
        let six_bytes_not_six_chars = "€€";
        assert_eq!(six_bytes_not_six_chars.len(), 6, "six bytes, two chars");
        assert!(
            !six_bytes_not_six_chars.is_char_boundary(2),
            "byte 2 must be mid-character or this proves nothing"
        );
        assert!(
            parse_hex_color(six_bytes_not_six_chars).is_none(),
            "a multibyte string is not a colour"
        );

        for input in ["ÀÁÂ", "#€€", "zzzzzz", "12345", "1234567", "", "##12345"] {
            assert!(parse_hex_color(input).is_none(), "rejected: {input:?}");
        }

        let c = parse_hex_color("#1a2B3c").expect("a valid colour");
        assert_eq!((c.r, c.g, c.b), (0x1a, 0x2b, 0x3c));
        let c = parse_hex_color("FFFFFF").expect("a valid colour");
        assert_eq!((c.r, c.g, c.b), (255, 255, 255));
    }

    pub(crate) fn sections_id(id: u64) -> NodeId {
        NodeId::from_parts(7, id).expect("fixture node id")
    }

    pub(crate) fn sections_boundary(
        id: u64,
        size: (i32, i32),
        vertical_margin: i32,
        headers: Vec<crate::docs::model::v1::HeaderFooterRef>,
        footers: Vec<crate::docs::model::v1::HeaderFooterRef>,
        landscape: bool,
    ) -> crate::docs::model::v1::SectionBoundary {
        use crate::docs::model::v1::{
            DocGrid, LineNumbering, NoteProperties, PageBorders, PageMargins, PageNumbering,
            PageOrientation, PageSize as ModelPageSize, PaperSource, SectionBoundary,
        };
        SectionBoundary {
            id: SectionId::new(sections_id(id)),
            page_size: ModelPageSize {
                width_twips: size.0,
                height_twips: size.1,
            },
            page_margins: PageMargins {
                top_twips: vertical_margin,
                bottom_twips: vertical_margin,
                start_twips: 1_440,
                end_twips: 1_440,
                header_twips: None,
                footer_twips: None,
                gutter_twips: None,
            },
            columns: default_section_columns(),
            headers,
            footers,
            section_type: None,
            title_page: None,
            vertical_alignment: None,
            page_numbering: PageNumbering::default(),
            doc_grid: DocGrid::default(),
            orientation: landscape.then_some(PageOrientation::Landscape),
            paper_source: PaperSource::default(),
            page_borders: PageBorders::default(),
            line_numbering: LineNumbering::default(),
            watermark: None,
            footnote_props: NoteProperties::default(),
            endnote_props: NoteProperties::default(),
            text_direction: None,
            bidi: false,
            section_change: None,
        }
    }

    fn sections_paragraph(id: u64, run: u64, text: &str, page_break: bool) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id: sections_id(id),
            properties: ParagraphProperties {
                page_break_before: Some(page_break),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![InlineNode::Run(Run {
                id: sections_id(run),
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })],
        })
    }

    fn sections_break_paragraph(id: u64, run: u64, text: &str, section: u64) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id: sections_id(id),
            properties: ParagraphProperties {
                page_break_before: Some(true),
                section_break: Some(SectionId::new(sections_id(section))),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![InlineNode::Run(Run {
                id: sections_id(run),
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })],
        })
    }

    fn sections_running_body(
        id: u64,
        run: u64,
        text: &str,
    ) -> crate::docs::model::v1::HeaderFooter {
        crate::docs::model::v1::HeaderFooter {
            blocks: vec![sections_paragraph(id, run, text, false)],
        }
    }

    fn sections_ref(kind: HeaderFooterKind, id: u64) -> crate::docs::model::v1::HeaderFooterRef {
        crate::docs::model::v1::HeaderFooterRef {
            kind,
            reference: HeaderFooterId::new(sections_id(id)),
        }
    }

    fn orientation_change_document() -> Document {
        let mut definitions = crate::docs::model::v1::Definitions::default();
        definitions.headers.insert(
            HeaderFooterId::new(sections_id(700)),
            sections_running_body(701, 702, "PORTRAIT HEADER"),
        );
        definitions.footers.insert(
            HeaderFooterId::new(sections_id(800)),
            sections_running_body(801, 802, "PORTRAIT FOOTER"),
        );
        definitions.headers.insert(
            HeaderFooterId::new(sections_id(710)),
            sections_running_body(711, 712, "LANDSCAPE HEADER"),
        );
        definitions.headers.insert(
            HeaderFooterId::new(sections_id(720)),
            sections_running_body(721, 722, "LANDSCAPE TITLE PAGE HEADER"),
        );
        definitions.footers.insert(
            HeaderFooterId::new(sections_id(810)),
            sections_running_body(811, 812, "LANDSCAPE FOOTER"),
        );
        definitions.sections.push(sections_boundary(
            900,
            (12_240, 15_840),
            1_440,
            vec![sections_ref(HeaderFooterKind::Default, 700)],
            vec![sections_ref(HeaderFooterKind::Default, 800)],
            false,
        ));
        definitions.sections.push(sections_boundary(
            901,
            (15_840, 12_240),
            2_880,
            vec![
                sections_ref(HeaderFooterKind::Default, 710),
                sections_ref(HeaderFooterKind::First, 720),
            ],
            vec![sections_ref(HeaderFooterKind::Default, 810)],
            true,
        ));
        let body = vec![
            sections_paragraph(1, 11, "Portrait page one", false),
            sections_paragraph(2, 12, "Portrait page two", true),
            sections_paragraph(3, 13, "Portrait page three", true),
            sections_break_paragraph(4, 14, "Portrait page four", 900),
            sections_paragraph(5, 15, "Landscape page five", false),
            sections_paragraph(6, 16, "Landscape page six", true),
        ];
        Document::new(sections_id(1000), body, definitions).expect("valid two-section document")
    }

    fn sections_body_nodes(blocks: &[BlockNode]) -> Vec<NodeId> {
        let mut nodes = Vec::new();
        collect_block_text(blocks, &mut nodes);
        nodes.into_iter().map(|(id, _)| id).collect()
    }

    fn sections_header_nodes(d: &WasmDocument, id: u64) -> Vec<NodeId> {
        let body = d
            .document
            .definitions()
            .headers
            .get(&HeaderFooterId::new(sections_id(id)))
            .expect("the fixture defines this header body");
        sections_body_nodes(&body.blocks)
    }

    #[test]
    fn running_content_caret_resolves_the_page_s_own_section() {
        let d = wasm_document(orientation_change_document());
        assert_eq!(d.page_count(), 6, "four portrait pages then two landscape");

        let on_page_3 = d
            .running_content_caret("header", 3)
            .expect("page 3 has a header");
        let node_3 = NodeId::from_str(&on_page_3.node()).expect("caret node");
        assert!(
            sections_header_nodes(&d, 700).contains(&node_3),
            "a page in section 1 edits section 1's header"
        );

        let on_page_5 = d
            .running_content_caret("header", 5)
            .expect("page 5 has a header");
        let node_5 = NodeId::from_str(&on_page_5.node()).expect("caret node");
        assert!(
            sections_header_nodes(&d, 710).contains(&node_5),
            "a page in the landscape section edits THAT section's header, not the first section's"
        );

        let footer_5 = d
            .running_content_caret("footer", 5)
            .expect("page 5 has a footer");
        let footer_node = NodeId::from_str(&footer_5.node()).expect("caret node");
        assert!(
            sections_body_nodes(
                &d.document
                    .definitions()
                    .footers
                    .get(&HeaderFooterId::new(sections_id(810)))
                    .expect("the landscape footer body")
                    .blocks
            )
            .contains(&footer_node),
            "the same rule for the footer"
        );
    }

    #[test]
    fn an_inherited_header_resolves_to_the_body_it_links_to() {
        let mut document = orientation_change_document();
        document.definitions_mut().sections[1].headers.clear();
        document.definitions_mut().sections[1].footers.clear();
        document.validate().expect("still a valid document");
        let d = wasm_document(document);

        let on_page_5 = d
            .running_content_caret("header", 5)
            .expect("the landscape section inherits a header");
        let node = NodeId::from_str(&on_page_5.node()).expect("caret node");
        assert!(
            sections_header_nodes(&d, 700).contains(&node),
            "link-to-previous resolves to the previous section's body"
        );
        let page_5: serde_json::Value =
            serde_json::from_str(&d.running_bands(5)).expect("page 5 bands");
        assert_eq!(page_5["section"], 2);
        assert_eq!(page_5["headerLinked"], true);
        assert_eq!(page_5["footerLinked"], true);
    }

    #[test]
    fn creating_a_header_links_the_section_the_page_is_on() {
        let mut document = orientation_change_document();
        document.definitions_mut().sections[0].headers.clear();
        document.definitions_mut().sections[1].headers.clear();
        document.definitions_mut().headers = Default::default();
        document
            .validate()
            .expect("a document with no header is valid");
        let mut d = wasm_document(document);

        let result = d
            .create_running_content("header", 5)
            .expect("create a header from page 5");
        let caret = NodeId::from_str(&result.node()).expect("caret node");
        let created = d.document.definitions().sections[1]
            .headers
            .iter()
            .find(|reference| reference.kind == HeaderFooterKind::Default)
            .map(|reference| reference.reference);
        assert!(
            created.is_some(),
            "the landscape section — the one page 5 belongs to — is what got the header"
        );
        assert!(
            d.document.definitions().sections[0].headers.is_empty(),
            "the first section was left alone"
        );
        let body = d
            .document
            .definitions()
            .headers
            .get(&created.expect("reference"))
            .expect("the created body");
        assert!(
            sections_body_nodes(&body.blocks).contains(&caret),
            "the reported caret is the new body's paragraph"
        );
        assert!(
            !d.layout.resident().pages[4].header.is_empty(),
            "page 5 now has a placed header"
        );
        assert!(
            d.layout.resident().pages[0].header.is_empty(),
            "page 1, in the section the user was not on, does not"
        );
    }

    #[test]
    fn the_first_page_variant_toggles_the_section_the_page_is_on() {
        let mut d = wasm_document(orientation_change_document());
        assert_eq!(
            d.running_variants(5),
            "{\"firstPage\":false,\"evenOdd\":false}",
            "the landscape section starts without a distinct first page"
        );

        d.set_first_page_variant(true, 5)
            .expect("toggle the variant from page 5");
        assert_eq!(
            d.document.definitions().sections[1].title_page,
            Some(true),
            "the landscape section is the one that changed"
        );
        assert_eq!(
            d.document.definitions().sections[0].title_page,
            None,
            "the first section was left alone"
        );
        assert_eq!(
            d.running_variants(5),
            "{\"firstPage\":true,\"evenOdd\":false}"
        );
        assert_eq!(
            d.running_variants(1),
            "{\"firstPage\":false,\"evenOdd\":false}",
            "and the read side is per section too"
        );
        let first_page_header = sections_header_nodes(&d, 720);
        let placed = d.layout.resident().pages[4]
            .header
            .iter()
            .filter_map(|placed| match &placed.fragment {
                crate::docs::layout::block::BlockFragment::Paragraph { id, .. } => Some(*id),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(
            placed.iter().any(|id| first_page_header.contains(id)),
            "page 5 now paints the landscape section's first-page header"
        );
    }

    #[test]
    fn the_first_page_band_edits_the_first_page_body() {
        let mut d = wasm_document(orientation_change_document());
        d.set_first_page_variant(true, 5).expect("variant on");

        let caret = d
            .running_content_caret("header", 5)
            .expect("page 5 has a first-page header");
        let node = NodeId::from_str(&caret.node()).expect("caret node");
        assert!(
            sections_header_nodes(&d, 720).contains(&node),
            "the caret is in the first-page body, not the section default"
        );
        let on_page_6 = d
            .running_content_caret("header", 6)
            .expect("page 6 has a header");
        let node_6 = NodeId::from_str(&on_page_6.node()).expect("caret node");
        assert!(
            sections_header_nodes(&d, 710).contains(&node_6),
            "a later page in the same section still shows the default variant"
        );
    }

    #[test]
    fn running_bands_report_each_page_s_own_section() {
        let d = wasm_document(orientation_change_document());
        let page_1: serde_json::Value =
            serde_json::from_str(&d.running_bands(1)).expect("page 1 bands");
        let page_5: serde_json::Value =
            serde_json::from_str(&d.running_bands(5)).expect("page 5 bands");
        assert_eq!(page_1["section"], 1);
        assert_eq!(page_1["sectionCount"], 2);
        assert_eq!(page_1["headerTwips"], 1_440);
        assert_eq!(page_1["footerTwips"], 1_440);
        assert_eq!(page_5["section"], 2, "page 5 belongs to the second section");
        assert_eq!(
            page_5["headerTwips"], 2_880,
            "and reports that section's own top margin"
        );
        assert_eq!(page_5["footerTwips"], 2_880);
        assert_eq!(page_5["headerLinked"], false, "its header is its own");
    }

    #[test]
    fn the_ruler_geometry_of_a_landscape_page_is_its_own_section() {
        let mut document = orientation_change_document();
        {
            let landscape = document
                .definitions_mut()
                .sections
                .get_mut(1)
                .expect("the fixture's second section");
            landscape.page_margins.start_twips = 2_880;
            landscape.page_margins.end_twips = 2_880;
        }
        let d = wasm_document(document);
        let portrait = d
            .page_ruler_geometry_inner(0)
            .expect("page 1 ruler geometry");
        let landscape = d
            .page_ruler_geometry_inner(4)
            .expect("page 5 ruler geometry");

        assert_eq!(portrait.width_twip, 12_240, "page 1 is portrait");
        assert_eq!(portrait.margin_start_twip, 1_440);
        assert_eq!(portrait.margin_end_twip, 1_440);

        assert_eq!(
            landscape.width_twip, 15_840,
            "page 5 is in the landscape section, so the ruler is as wide as the \
             paper — with `pageGeometry()` this was 12,240 and every tick was wrong"
        );
        assert_eq!(
            landscape.margin_start_twip, 2_880,
            "the landscape section's own margin, not the opening section's 1,440 \
             — the shaded zones have to line up with the paper underneath them"
        );
        assert_eq!(landscape.margin_end_twip, 2_880);
    }

    #[test]
    fn a_page_index_past_the_end_is_refused_rather_than_answered() {
        let d = wasm_document(orientation_change_document());
        let total = d.page_count();
        let err = d
            .page_ruler_geometry_inner(total)
            .expect_err("a page that does not exist has no ruler geometry");
        assert!(err.contains("out of range"), "{err}");
    }

    fn engine_source(raw: &str) -> String {
        let text = raw.replace("\r\n", "\n");
        let tests_at = text
            .find("\n#[cfg(test)]\nmod tests {")
            .expect("the test module marker");
        text[..tests_at].to_owned()
    }

    #[test]
    fn source_scanning_survives_windows_line_endings() {
        let lf = include_str!("mod.rs").replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        assert!(crlf.contains("\r\n"), "the fixture must actually be CRLF");
        assert_eq!(
            engine_source(&crlf),
            engine_source(&lf),
            "the engine slice must be identical however the file was checked out"
        );
    }

    fn choke_point_span(engine: &str) -> core::ops::Range<usize> {
        let start = engine
            .find("    fn apply_group(\n")
            .expect("the choke point `fn apply_group(`");
        let end = engine[start..]
            .find("\n    /// ")
            .map_or(engine.len(), |offset| start + offset);
        start..end
    }

    #[test]
    fn every_document_mutation_is_a_transaction() {
        let source = engine_source(include_str!("mod.rs"));
        let engine = source.as_str();
        let choke = choke_point_span(engine);

        for direct in ["crate::docs::edit::apply(", "apply_edit("] {
            assert!(
                !engine.contains(direct),
                "`{direct}` appears in the facade: an operation applied outside the \
                 transaction envelope is an edit the revision chain never sees"
            );
        }

        let applies: Vec<usize> = engine
            .match_indices(".apply(&mut self.document, transaction)")
            .map(|(index, _)| index)
            .collect();
        assert_eq!(
            applies.len(),
            1,
            "document mutation must have exactly one call site (found {}); a second \
             one would advance the revision chain from two places",
            applies.len()
        );
        assert!(
            choke.contains(&applies[0]),
            "the one mutation call site must be inside `apply_group`"
        );

        let built: Vec<usize> = engine
            .match_indices("Transaction::reserve(")
            .map(|(index, _)| index)
            .collect();
        assert_eq!(
            built.len(),
            1,
            "a transaction must be constructed in exactly one place (found {}); the \
             choke point is where protection and windowing are enforced",
            built.len()
        );
        assert!(
            choke.contains(&built[0]),
            "the one `Transaction::reserve` must be the choke point's own"
        );

        const MUTABLE_DEFINITIONS: &str = "definitions_mut(";
        assert!(
            !engine.contains(MUTABLE_DEFINITIONS),
            "the facade takes a mutable borrow of the definitions: a definition installed \
             outside the transaction envelope is not in the commit, so undo cannot remove \
             it and no other replica ever learns of it. Use `SetStyleDefinition`, \
             `SetAbstractNumbering`, `SetNumberingInstance` or `SetMediaReference`"
        );
        for planted in [
            "self.document.definitions_mut().media.insert(id, reference);",
            "let defs = self.document.definitions_mut();",
        ] {
            assert!(
                planted.contains(MUTABLE_DEFINITIONS),
                "the scan cannot see the write it is supposed to forbid: {planted}"
            );
        }

        for parallel in ["HistoryEntry", "push_history", "self.undo.", "self.redo."] {
            assert!(
                !engine.contains(parallel),
                "`{parallel}` is back in the facade: undo must be derived from the \
                 revision log, not maintained beside it"
            );
        }

        for (reader, expected) in [
            (
                "    pub fn can_undo(&self) -> bool {",
                "self.log.undo_target()",
            ),
            (
                "    pub fn can_redo(&self) -> bool {",
                "self.log.redo_target()",
            ),
            (
                "    pub fn undo_label(&self) -> String {",
                "self.log.undo_target()",
            ),
            (
                "    pub fn redo_label(&self) -> String {",
                "self.log.redo_target()",
            ),
            ("    fn undo_inner(&mut self)", "self.log.undo_target()"),
            ("    fn redo_inner(&mut self)", "self.log.redo_target()"),
        ] {
            let start = engine
                .find(reader)
                .unwrap_or_else(|| panic!("the history reader `{reader}`"));
            let end = engine[start..]
                .find("\n    }\n")
                .map_or(engine.len(), |offset| start + offset);
            let body: String = engine[start..end]
                .chars()
                .filter(|character| !character.is_whitespace())
                .collect();
            assert!(
                body.contains(expected),
                "`{reader}` must answer from the revision log (`{expected}`); a \
                 second source of truth for history is how the two used to drift"
            );
        }
    }

    fn lookup_visits(document: &WasmDocument, f: impl Fn(&WasmDocument)) -> u64 {
        crate::docs::edit::reset_block_visits();
        f(document);
        crate::docs::edit::block_visits()
    }

    fn picture_in_table_document() -> (Document, NodeId, NodeId) {
        use crate::docs::model::v1::FieldUpdateState;
        use crate::docs::model::v1::{
            Definitions, Drawing, Field, FieldKind, MediaReference, TableLook, TableRowProperties,
        };

        let media = MediaId::new(NodeId::from_parts(21, 900).unwrap());
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId21".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        let mut next = 1_u64;
        let mut id = move || {
            next += 1;
            NodeId::from_parts(21, next).unwrap()
        };
        let run = |id: NodeId, text: &str| {
            InlineNode::Run(Run {
                id,
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })
        };

        let destination = id();
        let destination_block = BlockNode::Paragraph(Paragraph {
            id: destination,
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(id(), "Destination")],
        });

        let cell_paragraph = id();
        let cell_block = BlockNode::Paragraph(Paragraph {
            id: cell_paragraph,
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                run(id(), "Logo "),
                InlineNode::Drawing(Box::new(Drawing {
                    hyperlink: None,
                    opacity: None,
                    id: id(),
                    media,
                    extent: Some(Extent {
                        width_emu: 914_400,
                        height_emu: 914_400,
                    }),
                    descr: Some("Company logo".to_owned()),
                    crop: None,
                    border: None,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                })),
                InlineNode::Field(Box::new(Field {
                    id: id(),
                    instruction: "PAGE".to_owned(),
                    kind: FieldKind::Page,
                    inlines: vec![run(id(), "7")],
                    form: None,
                    update: FieldUpdateState::default(),
                })),
            ],
        });

        let table = BlockNode::Table(Box::new(Table {
            id: id(),
            grid: Vec::new(),
            grid_change: None,
            properties: TableProperties {
                look: TableLook::default(),
                ..TableProperties::default()
            },
            rows: vec![TableRow {
                id: id(),
                properties: TableRowProperties::default(),
                cells: vec![TableCell {
                    id: id(),
                    properties: TableCellProperties::default(),
                    blocks: vec![cell_block],
                }],
            }],
        }));

        let document = Document::new(
            NodeId::from_parts(21, 1).unwrap(),
            vec![destination_block, table],
            definitions,
        )
        .expect("a valid picture-in-a-table document");
        (document, destination, cell_paragraph)
    }

    fn count_objects(blocks: &[BlockNode]) -> (usize, usize) {
        fn inlines(list: &[InlineNode], out: &mut (usize, usize)) {
            for inline in list {
                match inline {
                    InlineNode::Drawing(_) => out.0 += 1,
                    InlineNode::Field(_) => out.1 += 1,
                    InlineNode::Hyperlink(h) => inlines(&h.inlines, out),
                    _ => {}
                }
            }
        }
        fn blocks_of(list: &[BlockNode], out: &mut (usize, usize)) {
            for block in list {
                match block {
                    BlockNode::Paragraph(p) => inlines(&p.inlines, out),
                    BlockNode::Table(t) => {
                        for row in &t.rows {
                            for cell in &row.cells {
                                blocks_of(&cell.blocks, out);
                            }
                        }
                    }
                    BlockNode::Sdt(s) => blocks_of(&s.blocks, out),
                    BlockNode::AltChunk(_) => {}
                }
            }
        }
        let mut out = (0, 0);
        blocks_of(blocks, &mut out);
        out
    }

    #[test]
    fn structured_paste_carries_pictures_and_fields() {
        let (document, destination, cell_paragraph) = picture_in_table_document();
        let mut d = wasm_document(document);

        let (before_drawings, before_fields) = count_objects(d.document.body());
        assert_eq!(
            (before_drawings, before_fields),
            (1, 1),
            "the fixture holds one picture and one field before the copy"
        );

        let source = cell_paragraph.to_string();
        let json = d.copy_structured(&source, 0, &source, 0);
        assert!(
            json.contains("\"drawing\""),
            "the CLIPBOARD carries the picture, so any loss is the paste's: {json}"
        );
        assert!(
            json.contains("\"field\""),
            "the CLIPBOARD carries the field: {json}"
        );

        let target = destination.to_string();
        let target_len = d.paragraph_length(&target);
        d.paste_structured(&target, target_len, &target, target_len, json)
            .expect("structured paste");

        let (after_drawings, after_fields) = count_objects(d.document.body());
        assert_eq!(
            (after_drawings, after_fields),
            (2, 2),
            "the pasted copy keeps its picture and its field; got {after_drawings} \
             pictures and {after_fields} fields where the source had 1 of each plus \
             the pasted 1 of each"
        );
        d.document.validate().expect("valid after the paste");
    }

    #[allow(clippy::too_many_lines)]
    fn every_inline_kind_document() -> (Document, NodeId, NodeId) {
        use crate::docs::model::v1::FieldUpdateState;
        use crate::docs::model::v1::{
            AnchoredDrawing, Bookmark, BookmarkEnd, BookmarkId, Definitions, Drawing, EmbeddedKind,
            EmbeddedObject, EmbeddedPart, Field, FieldKind, FieldRange, FieldRangeEnd,
            FieldRangeId, FieldRangeStart, GroupPicture, GroupTextBox, HorizontalRule,
            HorizontalRuleAlign, InlineSdt, Math, MediaReference, MoveRangeEnd, MoveRangeStart,
            NoBreakHyphen, Note, NoteNumberMark, NoteReference, PositionalTab,
            PositionalTabAlignment, PositionalTabLeader, PositionalTabRelativeTo, SdtProperties,
            ShapeAdjustment, ShapeGeometry, SoftHyphen, Tab, TableLook, TableRowProperties,
            TextBox, WrapDistances,
        };
        use crate::docs::model::v1::{BookmarkStart, Break};

        let mut next = 1_u64;
        let mut id = move || {
            next += 1;
            NodeId::from_parts(31, next).unwrap()
        };
        let run = |id: NodeId, text: &str| {
            InlineNode::Run(Run {
                id,
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })
        };
        let paragraph = |id: NodeId, inlines: Vec<InlineNode>| {
            BlockNode::Paragraph(Paragraph {
                id,
                properties: ParagraphProperties::default().into(),
                inlines,
            })
        };

        let media = MediaId::new(NodeId::from_parts(31, 900).unwrap());
        let bookmark = BookmarkId::new(NodeId::from_parts(31, 901).unwrap());
        let comment = crate::docs::model::v1::CommentId::new(NodeId::from_parts(31, 902).unwrap());
        let note = NoteId::new(NodeId::from_parts(31, 903).unwrap());
        let field_range = FieldRangeId::new(NodeId::from_parts(31, 904).unwrap());
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId31".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        definitions.bookmarks.insert(
            bookmark,
            Bookmark {
                name: "_Target".to_owned(),
            },
        );
        definitions.comments.insert(
            comment,
            Comment {
                blocks: vec![paragraph(id(), vec![run(id(), "a remark")])],
                author: Some("Reviewer".to_owned()),
                initials: None,
                date: None,
                para_id: None,
                parent_para_id: None,
                done: false,
                durable_id: None,
                person: None,
            },
        );
        definitions.footnotes.insert(
            note,
            Note {
                blocks: vec![paragraph(id(), vec![run(id(), "the note body")])],
            },
        );
        definitions.field_ranges.insert(
            field_range,
            FieldRange {
                instruction: "TOC \\o".to_owned(),
                kind: FieldKind::Toc,
                update: FieldUpdateState::default(),
            },
        );

        let anchor = DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Column,
                position: HorizontalPosition::Offset(0),
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Paragraph,
                position: VerticalPosition::Offset(0),
            },
            wrap: WrapMode::None,
            wrap_text: None,
            wrap_distances: WrapDistances::default(),
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        };
        let extent = Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        };
        let cell_paragraph = id();
        let inlines =
            vec![
            run(id(), "text"),
            InlineNode::Tab(Tab { id: id() }),
            InlineNode::Break(Break {
                id: id(),
                kind: BreakKind::Line,
            }),
            InlineNode::Hyperlink(Box::new(Hyperlink {
                id: id(),
                target: HyperlinkTarget::Internal(InternalTarget {
                    anchor: "_Target".to_owned(),
                }),
                tooltip: None,
                inlines: vec![run(id(), "link")],
                history: false,
            })),
            InlineNode::Drawing(Box::new(Drawing {
                hyperlink: None,
                opacity: None,
                id: id(),
                media,
                extent: Some(extent),
                descr: Some("Company logo".to_owned()),
                crop: None,
                border: None,
                flip_h: false,
                flip_v: false,
                rotation: None,
            })),
            InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
                hyperlink: None,
                opacity: None,
                id: id(),
                media,
                extent,
                anchor: anchor.clone(),
                descr: None,
                relative_height: None,
                crop: None,
                border: None,
                flip_h: false,
                flip_v: false,
                rotation: None,
            })),
            InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
                id: id(),
                kind: EmbeddedKind::Chart,
                part: EmbeddedPart {
                    relationship_id: "rId40".to_owned(),
                    relationship_type:
                        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
                            .to_owned(),
                    part_name: "word/charts/chart1.xml".to_owned(),
                },
                extra_parts: Vec::new(),
                preview: None,
                extent,
                prog_id: None,
                anchor: None,
                relative_height: None,
            })),
            InlineNode::Field(Box::new(Field {
                id: id(),
                instruction: "PAGE".to_owned(),
                kind: FieldKind::Page,
                inlines: vec![run(id(), "7")],
                form: None,
                update: FieldUpdateState { locked: true, dirty: true },
            })),
            InlineNode::TextBox(Box::new(TextBox {
                hyperlink: None,
                id: id(),
                anchor: None,
                relative_height: None,
                extent: Some(extent),
                fill: None,
                border: None,
                body_properties: TextBoxBodyProperties::default(),
                blocks: vec![paragraph(id(), vec![run(id(), "in a box")])],
                shadow: None,
            })),
            InlineNode::Group(Box::new(WordprocessingGroup {
                id: id(),
                anchor: Some(anchor),
                relative_height: None,
                extent,
                transform: GroupTransform {
                    offset: PointEmu { x_emu: 0, y_emu: 0 },
                    extent,
                    child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                    child_extent: extent,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                },
                hyperlink: None,
                children: vec![
                    GroupChild::Picture(GroupPicture {
                        id: id(),
                        media,
                        offset: PointEmu { x_emu: 0, y_emu: 0 },
                        extent,
                        descr: None,
                        crop: None,
                        opacity: None,
                        hyperlink: None,
                        border: None,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    }),
                    GroupChild::TextBox(GroupTextBox {
                        id: id(),
                        offset: PointEmu { x_emu: 0, y_emu: 0 },
                        extent,
                        geometry: ShapeGeometry::Ellipse,
                        preset: None,
                        adjustments: vec![ShapeAdjustment {
                            name: "adj".to_owned(),
                            formula: "val 30000".to_owned(),
                        }],
                        blocks: vec![paragraph(id(), vec![run(id(), "in a grouped box")])],
                        fill: None,
                        border: None,
                        body_properties: TextBoxBodyProperties::default(),
                        hyperlink: None,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                        shadow: None,
                    }),
                ],
            })),
            InlineNode::NoteNumberMark(NoteNumberMark {
                id: id(),
                kind: NoteKind::Footnote,
                properties: RunProperties::default().into(),
            }),
            InlineNode::Revision(Box::new(Revision {
                id: id(),
                kind: RevisionKind::Insertion,
                author: Some("Author".to_owned()),
                date: None,
                revision_id: Some("12".to_owned()),
                editor_group: None,
                inlines: vec![run(id(), "inserted")],
            })),
            InlineNode::Sdt(Box::new(InlineSdt {
                id: id(),
                properties: SdtProperties {
                    tag: Some("title".to_owned()),
                    ..SdtProperties::default()
                },
                inlines: vec![run(id(), "controlled")],
            })),
            InlineNode::Math(Box::new(Math {
                id: id(),
                omml: "<m:oMath/>".to_owned(),
                text: "x+1".to_owned(),
                expression: None,
            })),
            InlineNode::Symbol(Box::new(Symbol {
                id: id(),
                font: "Wingdings".to_owned(),
                char: 0xF0FC,
                properties: RunProperties::default().into(),
            })),
            InlineNode::HorizontalRule(HorizontalRule {
                id: id(),
                align: HorizontalRuleAlign::Center,
                width_permille: 1000,
                thickness_emu: 12_700,
                color: Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 255,
                },
            }),
            InlineNode::NoBreakHyphen(NoBreakHyphen { id: id() }),
            InlineNode::SoftHyphen(SoftHyphen { id: id() }),
            InlineNode::PositionalTab(PositionalTab {
                id: id(),
                alignment: PositionalTabAlignment::Left,
                relative_to: PositionalTabRelativeTo::Margin,
                leader: PositionalTabLeader::None,
            }),
            InlineNode::BookmarkStart(BookmarkStart { id: id(), bookmark }),
            InlineNode::BookmarkEnd(BookmarkEnd { id: id(), bookmark }),
            InlineNode::CommentRangeStart(CommentRangeStart { id: id(), comment }),
            InlineNode::CommentRangeEnd(CommentRangeEnd { id: id(), comment }),
            InlineNode::CommentReference(CommentReference { id: id(), comment }),
            InlineNode::NoteReference(NoteReference {
                id: id(),
                kind: NoteKind::Footnote,
                note,
            }),
            InlineNode::FieldRangeStart(FieldRangeStart {
                id: id(),
                field: field_range,
            }),
            InlineNode::FieldRangeEnd(FieldRangeEnd {
                id: id(),
                field: field_range,
            }),
            InlineNode::MoveRangeStart(Box::new(MoveRangeStart {
                id: id(),
                kind: MoveKind::To,
                move_id: "3".to_owned(),
                name: "move1".to_owned(),
                author: Some("Author".to_owned()),
                date: None,
            })),
            InlineNode::MoveRangeEnd(MoveRangeEnd {
                id: id(),
                kind: MoveKind::To,
                move_id: "3".to_owned(),
            }),
        ];

        let destination = id();
        let document = Document::new(
            NodeId::from_parts(31, 1).unwrap(),
            vec![
                paragraph(destination, vec![run(id(), "Destination")]),
                BlockNode::Table(Box::new(Table {
                    id: id(),
                    grid: Vec::new(),
                    grid_change: None,
                    properties: TableProperties {
                        look: TableLook::default(),
                        ..TableProperties::default()
                    },
                    rows: vec![TableRow {
                        id: id(),
                        properties: TableRowProperties::default(),
                        cells: vec![TableCell {
                            id: id(),
                            properties: TableCellProperties::default(),
                            blocks: vec![paragraph(cell_paragraph, inlines)],
                        }],
                    }],
                })),
            ],
            definitions,
        )
        .expect("a valid every-inline-kind document");
        (document, destination, cell_paragraph)
    }

    fn inline_census(blocks: &[BlockNode]) -> BTreeMap<&'static str, usize> {
        fn name(inline: &InlineNode) -> &'static str {
            match inline {
                InlineNode::Run(_) => "run",
                InlineNode::Tab(_) => "tab",
                InlineNode::Break(_) => "break",
                InlineNode::Drawing(_) => "drawing",
                InlineNode::AnchoredDrawing(_) => "anchoredDrawing",
                InlineNode::EmbeddedObject(_) => "embeddedObject",
                InlineNode::Hyperlink(_) => "hyperlink",
                InlineNode::Field(_) => "field",
                InlineNode::TextBox(_) => "textBox",
                InlineNode::Group(_) => "group",
                InlineNode::NoteReference(_) => "noteReference",
                InlineNode::NoteNumberMark(_) => "noteNumberMark",
                InlineNode::CommentReference(_) => "commentReference",
                InlineNode::CommentRangeStart(_) => "commentRangeStart",
                InlineNode::CommentRangeEnd(_) => "commentRangeEnd",
                InlineNode::Revision(_) => "revision",
                InlineNode::BookmarkStart(_) => "bookmarkStart",
                InlineNode::BookmarkEnd(_) => "bookmarkEnd",
                InlineNode::FieldRangeStart(_) => "fieldRangeStart",
                InlineNode::FieldRangeEnd(_) => "fieldRangeEnd",
                InlineNode::MoveRangeStart(_) => "moveRangeStart",
                InlineNode::MoveRangeEnd(_) => "moveRangeEnd",
                InlineNode::Sdt(_) => "sdt",
                InlineNode::Math(_) => "math",
                InlineNode::Symbol(_) => "symbol",
                InlineNode::HorizontalRule(_) => "horizontalRule",
                InlineNode::NoBreakHyphen(_) => "noBreakHyphen",
                InlineNode::SoftHyphen(_) => "softHyphen",
                InlineNode::PositionalTab(_) => "positionalTab",
            }
        }
        fn inlines(list: &[InlineNode], out: &mut BTreeMap<&'static str, usize>) {
            for inline in list {
                *out.entry(name(inline)).or_default() += 1;
                match inline {
                    InlineNode::Hyperlink(node) => inlines(&node.inlines, out),
                    InlineNode::Field(node) => inlines(&node.inlines, out),
                    InlineNode::Revision(node) => inlines(&node.inlines, out),
                    InlineNode::Sdt(node) => inlines(&node.inlines, out),
                    InlineNode::TextBox(node) => visit(&node.blocks, out),
                    InlineNode::Group(node) => group(&node.children, out),
                    _ => {}
                }
            }
        }
        fn group(children: &[GroupChild], out: &mut BTreeMap<&'static str, usize>) {
            for child in children {
                match child {
                    GroupChild::TextBox(node) => visit(&node.blocks, out),
                    GroupChild::Group(nested) => group(&nested.children, out),
                    GroupChild::Picture(_) | GroupChild::Shape(_) => {}
                }
            }
        }
        fn visit(list: &[BlockNode], out: &mut BTreeMap<&'static str, usize>) {
            for block in list {
                match block {
                    BlockNode::Paragraph(p) => inlines(&p.inlines, out),
                    BlockNode::Table(t) => {
                        for row in &t.rows {
                            for cell in &row.cells {
                                visit(&cell.blocks, out);
                            }
                        }
                    }
                    BlockNode::Sdt(s) => visit(&s.blocks, out),
                    BlockNode::AltChunk(_) => {}
                }
            }
        }
        let mut out = BTreeMap::new();
        visit(blocks, &mut out);
        out
    }

    #[test]
    fn structured_paste_carries_every_inline_kind_and_reports_what_it_cannot() {
        let (document, destination, cell_paragraph) = every_inline_kind_document();
        let mut d = wasm_document(document);
        let before = inline_census(d.document.body());

        let source = cell_paragraph.to_string();
        let json = d.copy_structured(&source, 0, &source, 0);
        assert!(
            !json.is_empty(),
            "a table selection copies as a structured fragment"
        );

        let target = destination.to_string();
        let target_len = d.paragraph_length(&target);
        let result = d
            .paste_structured(&target, target_len, &target, target_len, json)
            .expect("structured paste");
        let after = inline_census(d.document.body());

        let carried = [
            "tab",
            "break",
            "hyperlink",
            "drawing",
            "anchoredDrawing",
            "embeddedObject",
            "field",
            "textBox",
            "group",
            "noteNumberMark",
            "revision",
            "sdt",
            "math",
            "symbol",
            "horizontalRule",
            "noBreakHyphen",
            "softHyphen",
            "positionalTab",
        ];
        let missing: Vec<&str> = carried
            .into_iter()
            .filter(|kind| {
                after.get(kind).copied().unwrap_or(0) != before.get(kind).copied().unwrap_or(0) * 2
            })
            .collect();
        assert!(
            missing.is_empty(),
            "a structured paste dropped {missing:?}; before {before:?} after {after:?}"
        );
        assert_eq!(
            after.get("run").copied().unwrap_or(0),
            before.get("run").copied().unwrap_or(0) * 2 - 1,
            "every run but the destination paragraph's own was duplicated"
        );
        let mut shaped = 0;
        visit_paragraphs_in(&d.document, &mut |paragraph| {
            for inline in &paragraph.inlines {
                if let InlineNode::Group(group) = inline {
                    for child in &group.children {
                        if let GroupChild::TextBox(text_box) = child
                            && text_box.geometry == crate::docs::model::v1::ShapeGeometry::Ellipse
                            && text_box
                                .adjustments
                                .iter()
                                .any(|guide| guide.formula == "val 30000")
                        {
                            shaped += 1;
                        }
                    }
                }
            }
        });
        assert_eq!(
            shaped, 2,
            "both the original and the pasted grouped text box kept their \
             preset geometry and its adjustment guide"
        );

        for marker in [
            "bookmarkStart",
            "bookmarkEnd",
            "commentRangeStart",
            "commentRangeEnd",
            "commentReference",
            "noteReference",
            "fieldRangeStart",
            "fieldRangeEnd",
            "moveRangeStart",
            "moveRangeEnd",
        ] {
            assert_eq!(
                after.get(marker).copied().unwrap_or(0),
                before.get(marker).copied().unwrap_or(0),
                "{marker} must not be duplicated inside one document"
            );
        }
        assert_eq!(
            result.paste_loss(),
            vec![
                "bookmark".to_owned(),
                "comment".to_owned(),
                "note".to_owned(),
                "fieldRange".to_owned(),
                "trackedMove".to_owned(),
            ],
            "the paste reports every family it degraded, so the host can say so"
        );

        d.document
            .validate()
            .expect("the pasted document is valid and can be exported");

        d.undo().expect("undo the structured paste");
        assert_eq!(
            inline_census(d.document.body()),
            before,
            "undo restores the document exactly"
        );
    }

    #[test]
    fn a_faithful_structured_paste_reports_no_loss() {
        let (document, destination, cell_paragraph) = picture_in_table_document();
        let mut d = wasm_document(document);
        let source = cell_paragraph.to_string();
        let json = d.copy_structured(&source, 0, &source, 0);
        let target = destination.to_string();
        let target_len = d.paragraph_length(&target);
        let result = d
            .paste_structured(&target, target_len, &target, target_len, json)
            .expect("structured paste");
        assert!(
            result.paste_loss().is_empty(),
            "a paste that carried everything reports nothing, got {:?}",
            result.paste_loss()
        );
    }

    #[test]
    fn structured_paste_carries_a_content_control_inside_a_cell() {
        use crate::docs::model::v1::{
            BlockSdt, Definitions, SdtProperties, TableLook, TableRowProperties,
        };

        let mut next = 1_u64;
        let mut id = move || {
            next += 1;
            NodeId::from_parts(32, next).unwrap()
        };
        let run = |id: NodeId, text: &str| {
            InlineNode::Run(Run {
                id,
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })
        };
        let paragraph = |id: NodeId, inlines: Vec<InlineNode>| {
            BlockNode::Paragraph(Paragraph {
                id,
                properties: ParagraphProperties::default().into(),
                inlines,
            })
        };
        let cell_paragraph = id();
        let destination = id();
        let document = Document::new(
            NodeId::from_parts(32, 1).unwrap(),
            vec![
                paragraph(destination, vec![run(id(), "Destination")]),
                BlockNode::Table(Box::new(Table {
                    id: id(),
                    grid: Vec::new(),
                    grid_change: None,
                    properties: TableProperties {
                        look: TableLook::default(),
                        ..TableProperties::default()
                    },
                    rows: vec![TableRow {
                        id: id(),
                        properties: TableRowProperties::default(),
                        cells: vec![TableCell {
                            id: id(),
                            properties: TableCellProperties::default(),
                            blocks: vec![BlockNode::Sdt(Box::new(BlockSdt {
                                id: id(),
                                properties: SdtProperties {
                                    tag: Some("cell".to_owned()),
                                    ..SdtProperties::default()
                                },
                                blocks: vec![paragraph(
                                    cell_paragraph,
                                    vec![run(id(), "controlled cell")],
                                )],
                            }))],
                        }],
                    }],
                })),
            ],
            Definitions::default(),
        )
        .expect("a valid content-control-in-a-cell document");

        let mut d = wasm_document(document);
        let source = cell_paragraph.to_string();
        let json = d.copy_structured(&source, 0, &source, 0);
        assert!(
            !json.is_empty(),
            "the table copies as a structured fragment"
        );
        let target = destination.to_string();
        let target_len = d.paragraph_length(&target);
        let result = d
            .paste_structured(&target, target_len, &target, target_len, json)
            .expect("a content control in a cell no longer fails the whole paste");
        assert!(result.paste_loss().is_empty());
        assert_eq!(
            body_table_ids(&d).len(),
            2,
            "the table arrived rather than being refused"
        );
        d.document.validate().expect("valid after the paste");
    }

    fn page_of(doc: &WasmDocument, node: NodeId) -> Option<usize> {
        (0..doc.page_count() as usize).find(|index| {
            doc.body_page_at(*index).is_some_and(|page| {
                page.placed
                    .iter()
                    .any(|placed| placed.fragment.node_id() == node)
            })
        })
    }

    fn sectioned_document(paragraphs: u64) -> WasmDocument {
        use crate::docs::model::v1::{Definitions, PageMargins, PageSize, SectionBoundary};
        let id = |n: u64| NodeId::from_parts(n, 311).expect("valid node id");
        let paragraph = |n: u64, text: &str| {
            BlockNode::Paragraph(Paragraph {
                id: id(n),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Run(Run {
                    id: id(n + 1),
                    properties: RunProperties::default().into(),
                    text: text.to_owned(),
                })],
            })
        };
        let body = (0..paragraphs)
            .map(|i| paragraph(100 + i * 10, &format!("Line {i}")))
            .collect();
        let section = SectionBoundary {
            id: SectionId::new(id(9)),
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
            columns: default_section_columns(),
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
        let document = Document::new(
            id(1),
            body,
            Definitions {
                sections: vec![section],
                ..Definitions::default()
            },
        )
        .expect("valid document");
        let package = write_document(&document, &BTreeMap::new()).expect("write");
        open_document(&package).expect("open a one-section document")
    }

    fn section_ids(doc: &WasmDocument) -> Vec<NodeId> {
        doc.document
            .definitions()
            .sections
            .iter()
            .map(|boundary| boundary.id.node_id())
            .collect()
    }

    #[test]
    fn a_suggestion_and_a_comment_after_a_tab_land_where_the_caret_is() {
        let mut d = open_document(b"a\tb").expect("open");
        let (node, text) = body_paragraphs(&d)[0].clone();
        assert_eq!(text, "a\tb", "the text importer keeps the tab as a tab");
        let order = |d: &WasmDocument| -> Vec<String> {
            fn walk(inlines: &[InlineNode], out: &mut Vec<String>) {
                for inline in inlines {
                    match inline {
                        InlineNode::Run(run) => out.push(run.text.clone()),
                        InlineNode::Tab(_) => out.push("TAB".to_owned()),
                        InlineNode::Revision(revision) => {
                            out.push("INS[".to_owned());
                            walk(&revision.inlines, out);
                            out.push("]".to_owned());
                        }
                        InlineNode::CommentRangeStart(_) => out.push("C(".to_owned()),
                        InlineNode::CommentRangeEnd(_) => out.push(")C".to_owned()),
                        _ => {}
                    }
                }
            }
            let mut out = Vec::new();
            walk(
                &find_paragraph(d.document.body(), node)
                    .expect("paragraph")
                    .inlines,
                &mut out,
            );
            out
        };
        d.suggest_insert(
            &node.to_string(),
            2,
            "X",
            Some("Tester".to_owned()),
            None,
            None,
        )
        .expect("a suggestion after the tab");
        assert_eq!(
            order(&d),
            vec!["a", "TAB", "INS[", "X", "]", "b"],
            "the suggestion sits between the tab and b"
        );
        d.undo().expect("undo the suggestion");
        d.add_comment_inner(
            &node.to_string(),
            2,
            &node.to_string(),
            3,
            "note",
            Some("Tester".to_owned()),
            None,
            None,
        )
        .expect("a comment over b");
        let saved = order(&d);
        let open = saved.iter().position(|s| s == "C(").expect("range start");
        let close = saved.iter().position(|s| s == ")C").expect("range end");
        assert_eq!(saved[open + 1..close], ["b".to_owned()], "{saved:?}");
        assert_eq!(saved[open - 1], "TAB", "{saved:?}");
    }

    #[test]
    fn a_section_break_starts_where_its_start_type_says_and_changes_no_geometry() {
        for (start, expected_pages) in [("continuous", 1u32), ("nextPage", 2)] {
            let mut d = sectioned_document(3);
            let paragraphs = body_paragraphs(&d);
            let (first, text) = paragraphs[0].clone();
            let (second, _) = paragraphs[1];
            let size_before = d.page_size(0).expect("page 0 size");
            let size_before = (size_before.width_twip(), size_before.height_twip());

            d.insert_section_break_inner(&first.to_string(), text.len() as u32, start)
                .unwrap_or_else(|_| panic!("a {start} section break inserts"));

            assert_eq!(
                d.page_count(),
                expected_pages,
                "a {start} break must paginate to {expected_pages} page(s)"
            );
            assert_eq!(
                page_of(&d, second),
                Some((expected_pages - 1) as usize),
                "and put the following paragraph there"
            );
            let last = d.page_size(d.page_count() - 1).expect("last page size");
            assert_eq!(
                (last.width_twip(), last.height_twip()),
                size_before,
                "the new section inherits the geometry, so no page changes size"
            );
            d.document.validate().expect("valid after a section break");
        }
    }

    #[test]
    fn a_section_break_undoes_in_one_step() {
        let mut d = sectioned_document(3);
        let before_sections = section_ids(&d);
        let before_paragraphs = body_paragraphs(&d);
        let (first, text) = before_paragraphs[0].clone();

        d.insert_section_break_inner(&first.to_string(), text.len() as u32, "nextPage")
            .expect("a section break inserts");
        assert_eq!(
            d.undo_label(),
            "Section break",
            "the history entry names the gesture"
        );
        assert_eq!(
            section_ids(&d).len(),
            before_sections.len() + 1,
            "one more section"
        );
        assert_eq!(
            body_paragraphs(&d).len(),
            before_paragraphs.len() + 1,
            "and one more paragraph"
        );

        d.undo().expect("undo");
        assert_eq!(
            section_ids(&d),
            before_sections,
            "ONE undo takes the section back out"
        );
        assert_eq!(
            body_paragraphs(&d),
            before_paragraphs,
            "and the same undo takes the paragraph split with it"
        );
        assert!(
            !d.can_undo(),
            "there is nothing left to undo: the split was one entry, not two"
        );
        d.document.validate().expect("valid after undo");
    }

    #[test]
    fn a_section_break_redoes_in_one_step() {
        let mut d = sectioned_document(3);
        let (first, text) = body_paragraphs(&d)[0].clone();
        d.insert_section_break_inner(&first.to_string(), text.len() as u32, "nextPage")
            .expect("a section break inserts");
        let after = section_ids(&d);
        d.undo().expect("undo");
        d.redo().expect("redo");
        assert_eq!(section_ids(&d), after, "redo restores the ordered list");
        assert_eq!(d.page_count(), 2, "and the pagination that went with it");
        d.document.validate().expect("valid after redo");
    }

    #[test]
    fn a_second_section_break_splices_its_boundary_in_body_order() {
        let mut d = sectioned_document(4);
        let paragraphs = body_paragraphs(&d);
        let (second, second_text) = paragraphs[1].clone();
        d.insert_section_break_inner(&second.to_string(), second_text.len() as u32, "nextPage")
            .expect("the first section break inserts");
        let [original, appended]: [NodeId; 2] = section_ids(&d)
            .try_into()
            .expect("two sections after the first break");

        let (first, first_text) = body_paragraphs(&d)[0].clone();
        d.insert_section_break_inner(&first.to_string(), first_text.len() as u32, "continuous")
            .expect("a second section break inserts");
        let ids = section_ids(&d);
        assert_eq!(ids.len(), 3, "three sections");
        assert_eq!(ids[0], original, "the first section keeps its place");
        assert_eq!(
            ids[2], appended,
            "and the body-level section stays last — the new one went in between"
        );
        d.document.validate().expect("valid after two breaks");
    }

    #[test]
    fn authored_breaks_survive_export_and_reopen() {
        let mut d = sectioned_document(3);
        let paragraphs = body_paragraphs(&d);
        let (first, first_text) = paragraphs[0].clone();
        let (third, third_text) = paragraphs[2].clone();

        d.insert_section_break(&first.to_string(), first_text.len() as u32, "nextPage")
            .expect("a section break inserts");
        d.insert_break(&third.to_string(), third_text.len() as u32, "page")
            .expect("a page break inserts");
        let pages = d.page_count();

        let package = write_document(&d.document, &BTreeMap::new()).expect("export");
        let reopened = open_document(&package).expect("reopen the exported package");

        let sections = &reopened.document.definitions().sections;
        assert_eq!(sections.len(), 2, "both sections came back");
        assert_eq!(
            sections[1].section_type,
            Some(SectionType::NextPage),
            "and the new section's start type with them"
        );
        let page_breaks: usize = reopened
            .document
            .body()
            .iter()
            .filter_map(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(&paragraph.inlines),
                _ => None,
            })
            .flatten()
            .filter(
                |inline| matches!(inline, InlineNode::Break(node) if node.kind == BreakKind::Page),
            )
            .count();
        assert_eq!(
            page_breaks, 1,
            "the w:br type=page came back as a page break"
        );
        assert_eq!(
            reopened.page_count(),
            pages,
            "and the reopened document paginates the same way"
        );
    }

    fn page_field_paragraph() -> (WasmDocument, NodeId) {
        use crate::docs::model::v1::FieldUpdateState;
        use crate::docs::model::v1::{Field, FieldKind};

        let mut next = 1_u64;
        let mut id = move || {
            next += 1;
            NodeId::from_parts(77, next).unwrap()
        };
        let run = |id: NodeId, text: &str| {
            InlineNode::Run(Run {
                id,
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })
        };
        let node = id();
        let paragraph = BlockNode::Paragraph(Paragraph {
            id: node,
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                run(id(), "Page "),
                InlineNode::Field(Box::new(Field {
                    id: id(),
                    instruction: "PAGE".to_owned(),
                    kind: FieldKind::Page,
                    inlines: vec![run(id(), "7")],
                    form: None,
                    update: FieldUpdateState::default(),
                })),
                run(id(), " of 9"),
            ],
        });
        let document = Document::new(
            NodeId::from_parts(77, 1).unwrap(),
            vec![paragraph],
            crate::docs::model::v1::Definitions::default(),
        )
        .expect("a valid page-field document");
        (wasm_document(document), node)
    }

    fn commented_text(paragraph: &Paragraph) -> String {
        let mut inside = false;
        let mut out = String::new();
        for inline in &paragraph.inlines {
            match inline {
                InlineNode::CommentRangeStart(_) => inside = true,
                InlineNode::CommentRangeEnd(_) => inside = false,
                other if inside => out.push_str(&node_plain_text(core::slice::from_ref(other))),
                _ => {}
            }
        }
        out
    }

    #[test]
    fn a_comment_after_a_page_field_encloses_the_selected_characters() {
        let (mut d, node) = page_field_paragraph();
        let key = node.to_string();
        assert_eq!(
            d.paragraph_length(&key),
            11,
            "the host addresses this paragraph as eleven bytes: \"Page 7 of 9\""
        );

        d.add_comment_inner(&key, 6, &key, 10, "four bytes", None, None, None)
            .expect("comment four bytes after the field");
        let paragraph = find_paragraph(d.document.body(), node).expect("the paragraph");
        assert_eq!(
            commented_text(paragraph),
            " of ",
            "the host selected bytes 6..10 of \"Page 7 of 9\", which is \" of \". \
             Charging the field zero bytes shifts the whole tail one byte left, so \
             the SAME offsets enclose \"of 9\" — a comment on the wrong characters, \
             with no refusal to notice"
        );

        let (mut d, node) = page_field_paragraph();
        let key = node.to_string();
        assert_eq!(
            d.paragraph_length(&key),
            11,
            "the host still addresses this paragraph as eleven bytes"
        );
        d.add_comment_inner(&key, 6, &key, 11, "after the field", None, None, None)
            .expect("comment the text after the field");
        let paragraph = find_paragraph(d.document.body(), node).expect("the paragraph");
        assert_eq!(
            commented_text(paragraph),
            " of 9",
            "the comment encloses what the host selected; charging the field zero \
             bytes slides both markers one byte to the left"
        );
    }

    #[test]
    fn every_review_length_answer_agrees_on_one_paragraph() {
        use crate::docs::model::v1::FieldUpdateState;
        use crate::docs::model::v1::{
            EmbeddedKind, EmbeddedObject, EmbeddedPart, Field, FieldKind, InlineSdt, Math, Note,
            NoteReference, SdtProperties,
        };

        let mut next = 1_u64;
        let mut id = move || {
            next += 1;
            NodeId::from_parts(78, next).unwrap()
        };
        let run = |id: NodeId, text: &str| {
            InlineNode::Run(Run {
                id,
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })
        };
        let note = NoteId::new(NodeId::from_parts(78, 900).unwrap());
        let inlines = vec![
            run(id(), "text"),
            InlineNode::Field(Box::new(Field {
                id: id(),
                instruction: "PAGE".to_owned(),
                kind: FieldKind::Page,
                inlines: vec![run(id(), "7")],
                form: None,
                update: FieldUpdateState::default(),
            })),
            InlineNode::NoteReference(NoteReference {
                id: id(),
                kind: NoteKind::Footnote,
                note,
            }),
            InlineNode::Math(Box::new(Math {
                id: id(),
                omml: "<m:oMath/>".to_owned(),
                text: "x+1".to_owned(),
                expression: None,
            })),
            InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
                id: id(),
                kind: EmbeddedKind::Chart,
                part: EmbeddedPart {
                    relationship_id: "rId7".to_owned(),
                    relationship_type:
                        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
                            .to_owned(),
                    part_name: "word/charts/chart1.xml".to_owned(),
                },
                extra_parts: Vec::new(),
                preview: None,
                extent: Extent {
                    width_emu: 914_400,
                    height_emu: 914_400,
                },
                prog_id: None,
                anchor: None,
                relative_height: None,
            })),
            InlineNode::Sdt(Box::new(InlineSdt {
                id: id(),
                properties: SdtProperties::default(),
                inlines: vec![
                    run(id(), "in a control"),
                    InlineNode::Field(Box::new(Field {
                        id: id(),
                        instruction: "NUMPAGES".to_owned(),
                        kind: FieldKind::NumPages,
                        inlines: vec![run(id(), "9")],
                        form: None,
                        update: FieldUpdateState::default(),
                    })),
                ],
            })),
        ];
        let node = id();
        let mut definitions = crate::docs::model::v1::Definitions::default();
        definitions.footnotes.insert(
            note,
            Note {
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: id(),
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![run(id(), "the note")],
                })],
            },
        );
        let document = Document::new(
            NodeId::from_parts(78, 1).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: node,
                properties: ParagraphProperties::default().into(),
                inlines: inlines.clone(),
            })],
            definitions,
        )
        .expect("a valid mixed-inline document");

        let notes = NoteAnchorLengths::of(&document);
        let anchor = inlines_anchor_len(&notes, &inlines);
        assert!(
            anchor > "textin a control".len() as u32,
            "the fixture must charge the non-run kinds something, or this guard \
             cannot tell a zero-returning length function from a correct one \
             (measured {anchor})"
        );

        let mut segments = Vec::new();
        review_segments(&notes, &inlines, false, &mut segments);
        let segment_total: u32 = segments.iter().map(|segment| segment.len).sum();
        assert_eq!(
            segment_total, anchor,
            "`review_segments` — the editing/markup offset map — must measure the \
             paragraph the same way the splices do"
        );

        let mut offset = 0;
        let mut items = Vec::new();
        collect_review_inline(
            &notes,
            &inlines,
            node,
            &mut offset,
            true,
            &BTreeMap::new(),
            &mut items,
        );
        assert_eq!(
            offset, anchor,
            "`collect_review_inline` — the walk that reports every revision's \
             anchor — must end where the paragraph ends"
        );
    }

    fn drawings_in_wrappers_document() -> (Document, [NodeId; 3]) {
        use crate::docs::model::v1::{
            Definitions, Drawing, Field, FieldKind, FieldUpdateState, InlineSdt, MediaId,
            MediaReference, SdtProperties,
        };

        let media = MediaId::new(NodeId::from_parts(61, 900).unwrap());
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId61".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        let mut next = 1u64;
        let mut id = move || {
            next += 1;
            NodeId::from_parts(61, next).unwrap()
        };
        let drawing = |id: NodeId| {
            InlineNode::Drawing(Box::new(Drawing {
                hyperlink: None,
                opacity: None,
                id,
                media,
                extent: Some(Extent {
                    width_emu: 914_400,
                    height_emu: 914_400,
                }),
                crop: None,
                descr: None,
                border: None,
                flip_h: false,
                flip_v: false,
                rotation: None,
            }))
        };
        let bare = id();
        let in_control = id();
        let in_field = id();
        let paragraph = BlockNode::Paragraph(Paragraph {
            id: id(),
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                drawing(bare),
                InlineNode::Sdt(Box::new(InlineSdt {
                    id: id(),
                    properties: SdtProperties::default(),
                    inlines: vec![drawing(in_control)],
                })),
                InlineNode::Field(Box::new(Field {
                    id: id(),
                    instruction: "MERGEFIELD Figure".to_owned(),
                    kind: FieldKind::Other {
                        keyword: "MERGEFIELD".to_owned(),
                    },
                    inlines: vec![drawing(in_field)],
                    form: None,
                    update: FieldUpdateState::default(),
                })),
            ],
        });
        let document = Document::new(
            NodeId::from_parts(61, 1).unwrap(),
            vec![paragraph],
            definitions,
        )
        .expect("a valid wrapped-drawing document");
        (document, [bare, in_control, in_field])
    }

    #[test]
    fn an_image_inside_a_content_control_or_a_field_can_be_selected() {
        let (document, [bare, in_control, in_field]) = drawings_in_wrappers_document();
        let d = wasm_document(document);
        let boxes = d.object_boxes();
        let selectable: Vec<NodeId> = boxes.iter().map(|object| object.subject).collect();
        assert!(
            selectable.contains(&bare),
            "the fixture must paint a bare inline image, or this guard cannot tell \
             a missing descent from a missing image ({selectable:?})"
        );
        for (node, where_it_is) in [
            (in_control, "an inline content control"),
            (in_field, "a field's cached result"),
        ] {
            assert!(
                selectable.contains(&node),
                "an image inside {where_it_is} is on the page with no selection \
                 handles: it cannot be clicked, moved, resized or given alt text. \
                 Selectable objects were {selectable:?}"
            );
        }
        assert!(
            boxes
                .iter()
                .all(|object| object.kind == "image" && !object.anchored),
            "all three are INLINE images; a float would be reported through \
             `page.anchored` instead and must not be mixed into this map"
        );
    }

    fn empty_body_document(seed: u64) -> (Document, NodeId) {
        use crate::docs::model::v1::Definitions;

        let paragraph = NodeId::from_parts(seed, 2).unwrap();
        let document = Document::new(
            NodeId::from_parts(seed, 1).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: paragraph,
                properties: ParagraphProperties::default().into(),
                inlines: Vec::new(),
            })],
            Definitions::default(),
        )
        .expect("a valid one-paragraph document");
        (document, paragraph)
    }

    fn painted_chart_primitives(d: &WasmDocument) -> usize {
        d.painted_layout()
            .pages
            .iter()
            .flat_map(|page| &page.placed)
            .filter_map(|placed| match &placed.fragment {
                BlockFragment::Paragraph { lines, .. } => Some(lines),
                _ => None,
            })
            .flat_map(|lines| &lines.lines)
            .flat_map(|line| &line.charts)
            .map(|chart| chart.primitives.len())
            .sum()
    }

    fn painted_glyphs(d: &WasmDocument) -> usize {
        d.painted_layout()
            .pages
            .iter()
            .flat_map(|page| &page.placed)
            .filter_map(|placed| match &placed.fragment {
                BlockFragment::Paragraph { lines, .. } => Some(lines),
                _ => None,
            })
            .flat_map(|lines| &lines.lines)
            .flat_map(|line| &line.runs)
            .map(|run| run.glyphs.len())
            .sum()
    }

    #[test]
    fn an_inserted_chart_draws_and_is_selectable_resizable_and_deletable() {
        for (seed, kind) in [
            "bar", "column", "line", "area", "scatter", "pie", "doughnut",
        ]
        .into_iter()
        .enumerate()
        {
            let (document, paragraph) = empty_body_document(700 + seed as u64);
            let mut d = wasm_document(document);
            d.insert_chart(&paragraph.to_string(), 0, kind)
                .unwrap_or_else(|err| panic!("inserting a {kind} chart: {err:?}"));

            assert!(
                painted_chart_primitives(&d) > 0,
                "an inserted {kind} chart painted no chart primitives at all"
            );
            assert_eq!(
                painted_glyphs(&d),
                0,
                "an inserted {kind} chart painted body glyphs, and the only text \
                 this paragraph can produce is the `[chart]` placeholder label: \
                 the projection is not drawable, so the insert produced a word"
            );

            let boxes = d.object_boxes();
            let chart_box = boxes
                .iter()
                .find(|object| object.kind == "chart")
                .unwrap_or_else(|| {
                    panic!(
                        "an inserted {kind} chart is on the page with no object box, \
                         so it cannot be clicked, resized or deleted: {:?}",
                        boxes.iter().map(|o| o.kind).collect::<Vec<_>>()
                    )
                });
            let object = chart_box.subject;
            assert_eq!(chart_box.root, object, "a chart is its own carrier");

            let capabilities = chart_box.capabilities;
            assert!(
                capabilities.can_resize && capabilities.resize_handles == INLINE_RESIZE_HANDLES,
                "a {kind} chart's extent is writable, so all eight grips are real: \
                 {capabilities:?}"
            );
            assert!(
                capabilities.can_delete,
                "a {kind} chart must be removable: {capabilities:?}"
            );
            for (claimed, name) in [
                (capabilities.can_alt_text, "canAltText"),
                (capabilities.can_crop, "canCrop"),
                (capabilities.can_move, "canMove"),
                (capabilities.can_wrap, "canWrap"),
                (capabilities.can_rotate, "canRotate"),
                (capabilities.can_fill, "canFill"),
                (capabilities.can_stroke, "canStroke"),
                (capabilities.can_edit_text, "canEditText"),
            ] {
                assert!(
                    !claimed,
                    "a {kind} chart advertises {name}, and `EmbeddedObject` carries \
                     no field for it: the command would error on a control the host \
                     drew as live"
                );
            }

            let before = d.object_rect(&object.to_string());
            let emu = |twips: i32| f64::from(twips) * EMU_PER_TWIP;
            d.resize_object(
                &object.to_string(),
                emu(before[1]),
                emu(before[2]),
                emu(before[3] / 2),
                emu(before[4] / 2),
            )
            .unwrap_or_else(|err| panic!("resizing a {kind} chart: {err:?}"));
            let after = d.object_rect(&object.to_string());
            assert!(
                after[3] < before[3] && after[4] < before[4],
                "a {kind} chart resize did not change its box: {before:?} -> {after:?}"
            );

            d.apply(Operation::DeleteObject { object })
                .unwrap_or_else(|err| panic!("deleting a {kind} chart: {err}"));
            assert!(
                d.object_boxes().is_empty(),
                "a deleted {kind} chart still has an object box"
            );
            assert!(
                d.document.definitions().charts.is_empty(),
                "a deleted {kind} chart left its projection behind, which makes \
                 every later validating edit — and the save — fail"
            );
            assert!(
                d.document.validate().is_ok(),
                "deleting a {kind} chart left the document invalid"
            );

            d.undo().expect("undo the chart delete");
            assert_eq!(
                d.document.definitions().charts.iter().count(),
                1,
                "undoing a {kind} chart delete restored the node without its \
                 projection, so the chart came back as a placeholder"
            );
            assert!(
                painted_chart_primitives(&d) > 0,
                "an undone {kind} chart delete painted no chart"
            );
        }
    }

    #[test]
    fn every_unavailable_capability_says_why() {
        let frame = ObjectFrame {
            handles: INLINE_RESIZE_HANDLES,
            rotation_60k: 0,
            can_rotate: true,
        };
        let no_grips = ObjectFrame {
            handles: 0,
            rotation_60k: 0,
            can_rotate: false,
        };
        let carriers: Vec<(&str, &str, bool, ObjectCapabilities)> = vec![
            (
                "inline image",
                "image",
                false,
                ObjectCapabilities::inline_image(frame),
            ),
            (
                "inline image that is a link's or a field's content",
                "image",
                false,
                ObjectCapabilities::inline_image(frame).in_text(false),
            ),
            (
                "inline chart inside a content control",
                "chart",
                false,
                ObjectCapabilities::inline_embedded_object(frame).in_text(false),
            ),
            (
                "inline text box",
                "textbox",
                false,
                ObjectCapabilities::inline_text_box(frame),
            ),
            (
                "inline chart",
                "chart",
                false,
                ObjectCapabilities::inline_embedded_object(frame),
            ),
            (
                "inline embedded object",
                "embedded",
                false,
                ObjectCapabilities::inline_embedded_object(no_grips),
            ),
            (
                "floating image",
                "image",
                true,
                ObjectCapabilities::floating("image", frame),
            ),
            (
                "floating text box",
                "textbox",
                true,
                ObjectCapabilities::floating("textbox", frame),
            ),
            (
                "floating shape",
                "shape",
                true,
                ObjectCapabilities::floating("shape", frame),
            ),
            (
                "group child shape",
                "shape",
                true,
                ObjectCapabilities::group_child("shape", frame),
            ),
            (
                "group child text box",
                "textbox",
                true,
                ObjectCapabilities::group_child("textbox", frame),
            ),
            (
                "group root",
                "group",
                true,
                ObjectCapabilities::group_root(frame),
            ),
            (
                "group root that cannot be scaled exactly",
                "group",
                true,
                ObjectCapabilities::group_root(no_grips),
            ),
        ];

        for (carrier, kind, anchored, capabilities) in carriers {
            let reasons = capability_refusals(kind, anchored, capabilities);
            for name in OBJECT_CAPABILITY_NAMES {
                let available = capabilities
                    .has(name)
                    .unwrap_or_else(|| panic!("{name} is not one of the capabilities"));
                let reason = reasons.get(name);
                assert_eq!(
                    available,
                    reason.is_none(),
                    "a {carrier} publishes {name} = {available} and \
                     {} a reason for it. A false capability with no reason is a \
                     control the host draws and cannot explain; a true one with a \
                     reason invites the host to explain away something that works",
                    if reason.is_some() { "also" } else { "no" }
                );
                let Some(reason) = reason else { continue };
                assert_ne!(
                    *reason,
                    objects::CAPABILITY_UNAVAILABLE,
                    "a {carrier}'s {name} fell through to the generic sentence. \
                     That value exists so an eleventh capability degrades instead \
                     of panicking in a getter; publishing it is a capability the \
                     reader is told nothing specific about, which is what this \
                     whole mechanism is for"
                );
                let (text, code) = crate::docs::edit::refusal::split(reason);
                assert!(
                    text.starts_with(crate::docs::edit::refusal::MARKER),
                    "a {carrier}'s {name} reason must carry the marker \
                     the editor shows as it is, or the reader gets \
                     the generic sentence instead: {reason:?}"
                );
                let code = code.unwrap_or_else(|| {
                    panic!(
                        "a {carrier}'s {name} reason carries no routing code, so a \
                         non-English reader cannot be given it in their own language: \
                         {reason:?}"
                    )
                });
                assert!(
                    code.starts_with("object."),
                    "an object capability's code belongs to the object namespace: \
                     {code:?}"
                );
                assert!(
                    text.len() > crate::docs::edit::refusal::MARKER.len() + 20,
                    "a {carrier}'s {name} reason must be a sentence, not a token: \
                     {text:?}"
                );
            }
        }
    }

    #[test]
    fn an_inline_pictures_refused_move_is_explained_in_the_commands_own_words() {
        let frame = ObjectFrame {
            handles: INLINE_RESIZE_HANDLES,
            rotation_60k: 0,
            can_rotate: true,
        };
        let inline = ObjectCapabilities::inline_image(frame);
        assert!(
            !inline.can_move && !inline.can_wrap,
            "an inline picture cannot be moved or wrapped in this build; if that \
             changes, this guard should be deleted rather than adjusted"
        );
        let reasons = capability_refusals("image", false, inline);
        assert_eq!(
            reasons.get("canMove").copied(),
            Some(objects::NOT_FLOATING_MOVE),
            "the capability must publish the SAME sentence \
             `setObjectAnchorPosition` throws, not a second wording of it"
        );
        assert_eq!(
            reasons.get("canWrap").copied(),
            Some(objects::NOT_FLOATING_WRAP),
            "and the same for wrapping"
        );
        let floating = ObjectCapabilities::floating("image", frame);
        let floating_reasons = capability_refusals("image", true, floating);
        assert!(
            !floating_reasons.contains_key("canMove") && !floating_reasons.contains_key("canWrap"),
            "a floating picture moves and wraps; publishing a reason for either \
             would have the host refuse something that works: {floating_reasons:?}"
        );
    }

    #[test]
    fn the_hit_payload_and_the_order_entry_carry_the_same_reasons() {
        let (document, paragraph) = empty_body_document(720);
        let mut d = wasm_document(document);
        d.insert_chart(&paragraph.to_string(), 0, "pie")
            .expect("insert a pie chart");
        let chart = d
            .object_boxes()
            .into_iter()
            .find(|object| object.kind == "chart")
            .expect("the inserted chart has an object box");
        let centre = (
            chart.rect.origin.x.raw() + chart.rect.size.width.raw() / 2,
            chart.rect.origin.y.raw() + chart.rect.size.height.raw() / 2,
        );
        let hit = d
            .object_at(chart.page, centre.0, centre.1)
            .expect("hit the chart");
        let from_hit: BTreeMap<String, String> =
            serde_json::from_str(&hit.capability_reasons()).expect("capabilityReasons JSON");
        assert!(
            from_hit.contains_key("canCrop") && from_hit.contains_key("canAltText"),
            "a chart cannot be cropped or described, so both must be explained: \
             {from_hit:?}"
        );
        assert!(
            !from_hit.contains_key("canDelete") && !from_hit.contains_key("canResize"),
            "and the two it CAN do must not be: {from_hit:?}"
        );
        let order: Vec<ObjectOrderEntryJson> =
            serde_json::from_str(&d.object_order()).expect("object order JSON");
        let entry = order
            .iter()
            .find(|entry| entry.subject == chart.subject.to_string())
            .expect("the chart has an order entry");
        assert_eq!(
            entry.capability_reasons, from_hit,
            "the two surfaces must explain one object identically"
        );
    }

    #[test]
    fn an_unpainted_chart_family_is_refused_with_a_sentence() {
        for kind in ["radar", "surface", "bubble", "", "Column", "pie3d"] {
            assert!(
                chart_group_for_kind(kind).is_none(),
                "{kind:?} is not one of the seven families this build paints, so \
                 `insert_chart` must refuse it"
            );
        }
        let message = unpainted_chart_refusal("radar");
        let (text, code) = crate::docs::edit::refusal::split(&message);
        assert_eq!(
            code,
            Some("chart.unpainted-family"),
            "the refusal must carry a routable code, or a non-English reader gets \
             the generic sentence: {message:?}"
        );
        assert!(
            text.starts_with(crate::docs::edit::refusal::MARKER),
            "and the marker the editor recognises: {text:?}"
        );
        assert!(
            text.contains("radar") && text.contains("doughnut"),
            "the sentence must name what was asked for AND what is available, or \
             the reader learns nothing: {text:?}"
        );
    }

    #[test]
    fn an_ole_preview_is_not_offered_a_pictures_capabilities() {
        use crate::docs::model::v1::{
            Definitions, EmbeddedObject, EmbeddedPart, MediaId, MediaReference,
        };

        let media = MediaId::new(NodeId::from_parts(62, 900).unwrap());
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId62".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/ole-preview.png".to_owned(),
            },
        );
        let object = NodeId::from_parts(62, 3).unwrap();
        let document = Document::new(
            NodeId::from_parts(62, 1).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: NodeId::from_parts(62, 2).unwrap(),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
                    id: object,
                    kind: EmbeddedKind::OleObject,
                    part: EmbeddedPart {
                        relationship_id: "rId7".to_owned(),
                        relationship_type:
                            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject"
                                .to_owned(),
                        part_name: "word/embeddings/oleObject1.bin".to_owned(),
                    },
                    extra_parts: Vec::new(),
                    preview: Some(media),
                    extent: Extent {
                        width_emu: 914_400,
                        height_emu: 914_400,
                    },
                    prog_id: None,
                    anchor: None,
                    relative_height: None,
                }))],
            })],
            definitions,
        )
        .expect("a valid OLE document");

        let mut d = wasm_document(document);
        let placed = d
            .object_boxes()
            .into_iter()
            .find(|candidate| candidate.subject == object)
            .expect("an OLE object painted as its preview picture has no selection handles");
        assert_eq!(
            placed.kind, "embedded",
            "its preview is a picture; the OBJECT is not, and the host switches on this"
        );
        assert!(
            !placed.capabilities.can_alt_text && !placed.capabilities.can_crop,
            "`EmbeddedObject` has no `descr` and no `srcRect`: both commands would \
             error. {:?}",
            placed.capabilities
        );
        assert!(placed.capabilities.can_resize && placed.capabilities.can_delete);
        d.apply(Operation::DeleteObject { object })
            .expect("an embedded object advertising canDelete must be deletable");
    }

    #[test]
    fn text_in_a_box_inside_a_content_control_is_findable() {
        use crate::docs::model::v1::{InlineSdt, SdtProperties, TextBox};

        let mut next = 1u64;
        let mut id = move || {
            next += 1;
            NodeId::from_parts(64, next).unwrap()
        };
        let run = |id: NodeId, text: &str| {
            InlineNode::Run(Run {
                id,
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })
        };
        let boxed = |id: NodeId, inner: NodeId, run_id: NodeId, text: &str| {
            InlineNode::TextBox(Box::new(TextBox {
                hyperlink: None,
                id,
                anchor: None,
                relative_height: None,
                extent: Some(Extent {
                    width_emu: 1_828_800,
                    height_emu: 914_400,
                }),
                fill: None,
                border: None,
                body_properties: crate::docs::model::v1::TextBoxBodyProperties::default(),
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: inner,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![run(run_id, text)],
                })],
                shadow: None,
            }))
        };
        let first = id();
        let plain_box = boxed(id(), first, id(), "findmeplain");
        let second = id();
        let controlled = InlineNode::Sdt(Box::new(InlineSdt {
            id: id(),
            properties: SdtProperties::default(),
            inlines: vec![boxed(id(), second, id(), "findmecontrolled")],
        }));
        let anchor = id();
        let document = Document::new(
            NodeId::from_parts(64, 1).unwrap(),
            vec![BlockNode::Paragraph(Paragraph {
                id: anchor,
                properties: ParagraphProperties::default().into(),
                inlines: vec![run(id(), "body"), plain_box, controlled],
            })],
            crate::docs::model::v1::Definitions::default(),
        )
        .expect("a valid text-box document");

        let d = wasm_document(document);
        let start = anchor.to_string();
        let plain = d.find_text("findmeplain", &start, 0, true, false);
        assert!(
            plain.found(),
            "the fixture must find text in a plain inline text box, or this guard \
             cannot tell a missing descent from a broken search"
        );
        let controlled = d.find_text("findmecontrolled", &start, 0, true, false);
        assert!(
            controlled.found(),
            "text in a box inside an inline content control is unsearchable while \
             being on the page and editable"
        );
        assert_eq!(
            controlled.start_node(),
            second.to_string(),
            "the match is reported against the paragraph inside the box, which is \
             the node the caret has to move to"
        );
    }

    fn wide_field_paragraph() -> (WasmDocument, NodeId) {
        use crate::docs::model::v1::{Field, FieldKind, FieldUpdateState};

        let mut next = 1_u64;
        let mut id = move || {
            next += 1;
            NodeId::from_parts(65, next).unwrap()
        };
        let run = |id: NodeId, text: &str| {
            InlineNode::Run(Run {
                id,
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })
        };
        let node = id();
        let paragraph = BlockNode::Paragraph(Paragraph {
            id: node,
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                run(id(), "Page "),
                InlineNode::Field(Box::new(Field {
                    id: id(),
                    instruction: "PAGE".to_owned(),
                    kind: FieldKind::Page,
                    inlines: vec![run(id(), "123")],
                    form: None,
                    update: FieldUpdateState::default(),
                })),
                run(id(), " of 9"),
            ],
        });
        let document = Document::new(
            NodeId::from_parts(65, 1).unwrap(),
            vec![paragraph],
            crate::docs::model::v1::Definitions::default(),
        )
        .expect("a valid wide-field document");
        (wasm_document(document), node)
    }

    #[test]
    fn a_comment_range_inside_a_field_result_is_refused_with_a_readable_reason() {
        let (mut d, node) = page_field_paragraph();
        let key = node.to_string();
        assert!(
            d.add_comment_inner(&key, 0, &key, 6, "spans the field", None, None, None)
                .is_ok(),
            "a range that encloses the whole field ends on an inline boundary"
        );

        let (mut d, node) = page_field_paragraph();
        let key = node.to_string();
        assert!(
            d.add_comment_inner(&key, 0, &key, 11, "everything", None, None, None)
                .is_ok(),
            "commenting the whole paragraph must work once every inline is measured"
        );

        let (mut d, node) = wide_field_paragraph();
        let key = node.to_string();
        let error = d
            .add_comment_inner(&key, 0, &key, 6, "half a field", None, None, None)
            .expect_err("an offset inside a field's result has no marker position");
        assert_eq!(
            error, COMMENT_RANGE_REFUSAL,
            "the refusal must be the one constant the host shows, readable on a \
             native target rather than destroyed by a `JsValue` panic"
        );
    }

    #[test]
    fn the_two_faces_of_the_container_set_agree() {
        fn gather(blocks: &[BlockNode], out: &mut Vec<InlineNode>) {
            for block in blocks {
                match block {
                    BlockNode::Paragraph(paragraph) => {
                        fn walk(inlines: &[InlineNode], out: &mut Vec<InlineNode>) {
                            for inline in inlines {
                                out.push(inline.clone());
                                match inline_descent(inline) {
                                    InlineDescent::Inlines(nested) => walk(nested, out),
                                    InlineDescent::Blocks(blocks) => gather(blocks, out),
                                    InlineDescent::Group(children) => {
                                        group_block_stories(children, &mut |blocks| {
                                            gather(blocks, out);
                                        });
                                    }
                                    InlineDescent::Leaf => {}
                                }
                            }
                        }
                        walk(&paragraph.inlines, out);
                    }
                    BlockNode::Table(table) => {
                        for row in &table.rows {
                            for cell in &row.cells {
                                gather(&cell.blocks, out);
                            }
                        }
                    }
                    BlockNode::Sdt(sdt) => gather(&sdt.blocks, out),
                    BlockNode::AltChunk(_) => {}
                }
            }
        }

        let (document, _, _) = every_inline_kind_document();
        let mut kinds = Vec::new();
        gather(document.body(), &mut kinds);
        assert!(
            kinds.len() >= 25,
            "the fixture must reach one of nearly every `InlineNode` variant — \
             found {}, which means the gather is not descending and this guard is \
             checking far less than it claims",
            kinds.len()
        );

        let mut containers = 0;
        for inline in &mut kinds {
            let immutable = contained_inlines(inline).is_some();
            let mutable = contained_inlines_mut(inline).is_some();
            assert_eq!(
                immutable,
                mutable,
                "`contained_inlines` and `contained_inlines_mut` disagree about \
                 {:.60}: a walk that reads the tree and a walk that rewrites it \
                 would descend different containers",
                format!("{inline:?}")
            );
            if immutable {
                containers += 1;
            }
        }
        assert!(
            containers > 0,
            "the fixture must hold at least one inline CONTAINER, or agreement is \
             vacuous"
        );
    }

    #[test]
    fn no_module_writes_the_refusal_marker_by_hand() {
        let sources = [
            ("lib.rs", include_str!("mod.rs")),
            ("objects.rs", include_str!("objects.rs")),
            ("references.rs", include_str!("references.rs")),
            ("toc.rs", include_str!("toc.rs")),
            ("diff.rs", include_str!("diff.rs")),
            ("window.rs", include_str!("window.rs")),
        ];
        let mut scanned = 0usize;
        for (name, source) in sources {
            let normalised = source.replace("\r\n", "\n");
            let production = normalised
                .split_once("\n#[cfg(test)]\nmod tests {")
                .map_or(normalised.as_str(), |(head, _)| head);
            scanned += 1;
            assert!(
                !production.contains("\"refused: "),
                "{name} writes the refusal marker as a literal; use \
                 `refused!(\"code\", \"Sentence.\")` so the refusal carries a code a \
                 host can translate (`crate::docs::edit::refusal`)"
            );
        }
        assert_eq!(
            scanned, 6,
            "every module of this crate must be scanned, or the rule is unenforced \
             in the one that is not"
        );
    }

    #[test]
    fn table_info_merge_state_is_linear_in_the_table_not_its_square() {
        fn visits(rows: u32) -> u64 {
            let mut d = open_document(b"Table").expect("open plain text");
            let body = body_paragraph(&d);
            let anchor = d.insert_table(&body, rows, 4).expect("insert").node();
            let table = table_of(&d, &anchor);
            let cells = cell_paragraphs(&d, table);
            d.merge_table_cell_range(&cells[0][0], &cells[1][1])
                .expect("merge");
            let probe = cell_paragraphs(&d, table)[2][0].clone();
            lookup_visits(&d, |d| {
                let info = d.table_info(&probe);
                assert!(info.found() && !info.merged(), "the probe cell is plain");
                assert_eq!(
                    info.resizable_column_boundaries(),
                    vec![0, 1, 2],
                    "and the answer is the same at both sizes, so the ratio is \
                     comparing equal work"
                );
            })
        }
        let small = visits(8);
        let large = visits(16);
        assert!(
            large < small * 3 || (small == 0 && large == 0),
            "merge geometry must cost the table once, not once per cell: \
             {small} block visits at 8 rows and {large} at 16"
        );
    }

    #[test]
    fn a_cell_holding_a_boxed_story_in_a_content_control_refuses_a_text_range() {
        use crate::docs::model::v1::{
            InlineSdt, SdtProperties, Table, TableCell, TableCellProperties, TableLook,
            TableProperties, TableRow, TableRowProperties, TextBox,
        };

        let mut next = 1u64;
        let mut id = move || {
            next += 1;
            NodeId::from_parts(66, next).unwrap()
        };
        let run = |id: NodeId, text: &str| {
            InlineNode::Run(Run {
                id,
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })
        };
        let paragraph = |id: NodeId, inlines: Vec<InlineNode>| {
            BlockNode::Paragraph(Paragraph {
                id,
                properties: ParagraphProperties::default().into(),
                inlines,
            })
        };
        fn boxed_story(id: &mut impl FnMut() -> NodeId, inner_text: &str) -> InlineNode {
            let inner = id();
            let run_id = id();
            let box_id = id();
            let run = InlineNode::Run(Run {
                id: run_id,
                properties: RunProperties::default().into(),
                text: inner_text.to_owned(),
            });
            InlineNode::TextBox(Box::new(TextBox {
                hyperlink: None,
                id: box_id,
                anchor: None,
                relative_height: None,
                extent: Some(Extent {
                    width_emu: 1_828_800,
                    height_emu: 914_400,
                }),
                fill: None,
                border: None,
                body_properties: crate::docs::model::v1::TextBoxBodyProperties::default(),
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: inner,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![run],
                })],
                shadow: None,
            }))
        }

        let plain_cell_paragraph = id();
        let plain_cell = TableCell {
            id: id(),
            properties: TableCellProperties::default(),
            blocks: vec![paragraph(
                plain_cell_paragraph,
                vec![run(id(), "cell "), boxed_story(&mut id, "plain box")],
            )],
        };
        let controlled_cell_paragraph = id();
        let controlled_box = boxed_story(&mut id, "controlled box");
        let controlled_cell = TableCell {
            id: id(),
            properties: TableCellProperties::default(),
            blocks: vec![paragraph(
                controlled_cell_paragraph,
                vec![
                    run(id(), "cell "),
                    InlineNode::Sdt(Box::new(InlineSdt {
                        id: id(),
                        properties: SdtProperties::default(),
                        inlines: vec![controlled_box],
                    })),
                ],
            )],
        };
        let ordinary_cell_paragraph = id();
        let ordinary_cell = TableCell {
            id: id(),
            properties: TableCellProperties::default(),
            blocks: vec![paragraph(
                ordinary_cell_paragraph,
                vec![run(id(), "just text")],
            )],
        };

        let table = BlockNode::Table(Box::new(Table {
            id: id(),
            grid: Vec::new(),
            grid_change: None,
            properties: TableProperties {
                look: TableLook::default(),
                ..TableProperties::default()
            },
            rows: vec![TableRow {
                id: id(),
                properties: TableRowProperties::default(),
                cells: vec![plain_cell, controlled_cell, ordinary_cell],
            }],
        }));
        let document = Document::new(
            NodeId::from_parts(66, 1).unwrap(),
            vec![table, paragraph(id(), vec![run(id(), "after")])],
            crate::docs::model::v1::Definitions::default(),
        )
        .expect("a valid boxed-cell document");

        let d = wasm_document(document);
        assert!(
            d.cell_text_range(&ordinary_cell_paragraph.to_string())
                .found(),
            "a cell of ordinary text must have a text range, or this guard cannot \
             tell detection from `cellTextRange` never answering"
        );
        assert!(
            !d.cell_text_range(&plain_cell_paragraph.to_string()).found(),
            "a cell holding a plain inline text box must refuse a contiguous range"
        );
        assert!(
            !d.cell_text_range(&controlled_cell_paragraph.to_string())
                .found(),
            "a cell holding a text box inside an inline content control handed back \
             a contiguous range straight across a separate editing surface"
        );
    }
}

#[cfg(test)]
mod batch5_paragraph_tests {
    use super::*;

    #[test]
    fn paragraph_border_authoring_only_accepts_distinct_rendered_patterns() {
        for style in [
            "single",
            "double",
            "dotted",
            "dashed",
            "dotDash",
            "dotDotDash",
        ] {
            assert_eq!(paragraph_border_style_token(style).unwrap(), style);
        }
        assert_eq!(
            paragraph_border_style_token("dashSmallGap").unwrap(),
            "dashed"
        );
        assert_eq!(
            paragraph_border_style_token("dashDotStroked").unwrap(),
            "dotDash"
        );
        for style in ["nil", "none"] {
            assert_eq!(paragraph_border_style_token(style).unwrap(), "none");
        }
        for style in [
            "triple",
            "wave",
            "doubleWave",
            "thick",
            "thickThinLargeGap",
            "unrecognized",
        ] {
            assert!(
                paragraph_border_style_token(style).is_err(),
                "unsupported {style} must not silently paint as a single line"
            );
        }
    }

    #[test]
    fn advanced_borders_replace_style_keep_between_and_clear_every_edge() {
        let mut p = ParagraphProperties::default();
        let edge = BorderEdge {
            style: "double".into(),
            size_eighth_points: Some(24),
            color: Some(RgbColor {
                r: 12,
                g: 34,
                b: 56,
            }),
            space_points: Some(7),
            theme_color: None,
        };
        apply_advanced_border(&mut p, "box", &edge);
        apply_advanced_border(&mut p, "between", &edge);
        assert_eq!(p.borders.between.as_ref().unwrap().style, "double");
        assert_eq!(p.borders.top.as_ref().unwrap().space_points, Some(7));
        let changed = BorderEdge {
            style: "dotted".into(),
            ..edge.clone()
        };
        apply_advanced_border(&mut p, "top", &changed);
        assert_eq!(p.borders.top.as_ref().unwrap().style, "dotted");
        assert_eq!(
            p.borders.bottom.as_ref().unwrap().size_eighth_points,
            Some(24)
        );
        apply_advanced_border(&mut p, "none", &edge);
        assert_eq!(p.borders.top.as_ref().unwrap().style, "none");
        assert_eq!(p.borders.between.as_ref().unwrap().style, "none");
    }

    #[test]
    fn clear_presentation_keeps_structural_properties() {
        let style = StyleId::new(NodeId::from_parts(77, 1).unwrap());
        let section = SectionId::new(NodeId::from_parts(77, 2).unwrap());
        let numbering = crate::docs::model::v1::NumberingRef {
            instance: crate::docs::model::v1::NumberingInstanceId::new(
                NodeId::from_parts(77, 3).unwrap(),
            ),
            level: 2,
        };
        let mut p = ParagraphProperties {
            style_ref: Some(style),
            section_break: Some(section),
            numbering: Some(numbering),
            alignment: Some(Alignment::Center),
            bidi: Some(true),
            widow_control: Some(false),
            contextual_spacing: Some(true),
            outline_level: Some(2),
            numbering_none: true,
            tabs: vec![TabStop {
                position_twips: 1440,
                alignment: TabAlignment::Center,
                leader: tab_leader_from_code(1),
            }],
            ..Default::default()
        };
        reset_paragraph_presentation(&mut p);
        assert_eq!(p.style_ref, Some(style));
        assert_eq!(p.section_break, Some(section));
        assert_eq!(p.numbering, Some(numbering));
        assert!(p.numbering_none);
        assert!(p.alignment.is_none());
        assert!(p.bidi.is_none());
        assert!(p.widow_control.is_none());
        assert!(p.contextual_spacing.is_none());
        assert!(p.outline_level.is_none());
        assert!(p.tabs.is_empty());
    }

    #[test]
    fn tab_leaders_are_distinct_and_roundtrip() {
        for code in 0..=5 {
            assert_eq!(tab_leader_code(tab_leader_from_code(code)), i32::from(code));
        }
    }
}

mod autocorrect;
mod character_format;
mod language;
