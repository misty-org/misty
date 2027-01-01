use std::collections::{BTreeMap, BTreeSet};

use crate::docs::model::IdGenerator;
use crate::docs::model::v1::FieldUpdateState;
use crate::docs::model::v1::{
    AbstractNumbering, AbstractNumberingId, Alignment, BlockNode, Bookmark, BookmarkEnd,
    BookmarkId, BookmarkStart, BorderEdge, Break, BreakKind, CellMargins, CellVerticalAlignment,
    Color, Comment, CommentId, CommentReference, Definitions, Document, DocumentDefaults, Drawing,
    Extent, ExternalTarget, Field, FieldKind, FontName, FontRef, GridColumn, HeightRule, Hyperlink,
    HyperlinkTarget, Indentation, InlineNode, InternalTarget, LevelJustification, LevelSuffix,
    MAX_DESCR_BYTES, MAX_EMU, MAX_TABLE_DEPTH, MediaId, MediaReference, Note, NoteId, NoteKind,
    NoteReference, NumberFormat, NumberingInstance, NumberingInstanceId, NumberingLevel,
    NumberingOverride, NumberingRef, Paragraph, ParagraphProperties, RgbColor, RowHeight, Run,
    RunProperties, Shading, Spacing, Tab, Table, TableBorders, TableCell, TableCellProperties,
    TableProperties, TableRow, TableRowProperties, TableWidth, VerticalAlignment, VerticalMerge,
    WidthType,
};
use crate::docs::model::v1::{
    AnchorHorizontal, AnchorVertical, AnchoredDrawing, DrawingAnchor, HorizontalAlign,
    HorizontalAnchor, HorizontalPosition, VerticalAlign, VerticalAnchor, VerticalPosition,
    WrapDistances, WrapMode,
};
use crate::docs::model::v1::{
    BlockSdt, FormCheckBox, FormDropDown, FormFieldData, FormFieldKind, FormTextInput, Revision,
    RevisionKind, SdtControlKind, SdtProperties, TextBox,
};
use crate::docs::model::v1::{
    DashStyle, Fill, GradientKind, GradientStop, GroupChild, GroupPicture, GroupShape,
    GroupTransform, MAX_GROUP_DEPTH, PointEmu, Rgba, ShapeGeometry, ShapeStroke,
    WordprocessingGroup,
};
use crate::docs::model::v1::{Style as ModelStyle, StyleId, StyleKind};
use crate::docs::package::CancellationToken;
use quick_xml::NsReader;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};

use crate::docs::odf::{OdfError, OdfVersion};

const OFFICE_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const TEXT_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const SCRIPT_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:script:1.0";
const XLINK_NS: &[u8] = b"http://www.w3.org/1999/xlink";
const STYLE_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:style:1.0";
const FO_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";
const TABLE_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:table:1.0";
const DRAW_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0";
const SVG_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0";
const FORM_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:form:1.0";
const DC_NS: &[u8] = b"http://purl.org/dc/elements/1.1/";
const MAX_NAMESPACE_DECLARATIONS_PER_ELEMENT: usize = 4_096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NamespaceKind {
    Office,
    Text,
    Script,
    Xlink,
    Style,
    Fo,
    Table,
    Draw,
    Svg,
    Dc,
    Form,
    Foreign,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ResolvedName {
    namespace: NamespaceKind,
    local: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ModelOutcome {
    Mapped,
    Degraded,
    Omitted,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RetentionOutcome {
    Preserved,
    NotRetained,
    Blocked,
    Rejected,
    NotApplicable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompatibilityEntry {
    pub feature: String,
    pub occurrences: u32,
    pub model_outcome: ModelOutcome,
    pub retention_outcome: RetentionOutcome,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CompatibilityReport {
    pub entries: Vec<CompatibilityEntry>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OdtImport {
    pub document: Document,
    pub report: CompatibilityReport,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OdfImportLimits {
    pub max_content_bytes: usize,
    pub max_styles_bytes: usize,
    pub max_xml_depth: usize,
    pub max_xml_elements: usize,
    pub max_xml_attributes: usize,
    pub max_xml_attribute_bytes: usize,
    pub max_xml_name_bytes: usize,
    pub max_paragraphs: usize,
    pub max_inline_nodes: usize,
    pub max_lists: usize,
    pub max_list_depth: usize,
    pub max_tables: usize,
    pub max_table_rows: usize,
    pub max_table_cells: usize,
    pub max_table_depth: usize,
    pub max_notes: usize,
    pub max_text_bytes: usize,
    pub max_space_repeat: usize,
    pub max_report_features: usize,
    pub max_retained_parts: usize,
    pub max_retained_part_bytes: usize,
    pub max_retained_total_bytes: usize,
}

impl OdfImportLimits {
    pub const HARD_MAX_CONTENT_BYTES: usize = 512 * 1024 * 1024;
    pub const HARD_MAX_STYLES_BYTES: usize = 512 * 1024 * 1024;
    pub const HARD_MAX_XML_DEPTH: usize = 256;
    pub const HARD_MAX_XML_ELEMENTS: usize = 8_000_000;
    pub const HARD_MAX_XML_ATTRIBUTES: usize = 24_000_000;
    pub const HARD_MAX_XML_ATTRIBUTE_BYTES: usize = 512 * 1024 * 1024;
    pub const HARD_MAX_XML_NAME_BYTES: usize = 4_096;
    pub const HARD_MAX_PARAGRAPHS: usize = 2_000_000;
    pub const HARD_MAX_INLINE_NODES: usize = 16_000_000;
    pub const HARD_MAX_LISTS: usize = 2_000_000;
    pub const HARD_MAX_LIST_DEPTH: usize = 256;
    pub const HARD_MAX_TABLES: usize = 1_000_000;
    pub const HARD_MAX_TABLE_ROWS: usize = 2_000_000;
    pub const HARD_MAX_TABLE_CELLS: usize = 16_000_000;
    pub const HARD_MAX_TABLE_DEPTH: usize = MAX_TABLE_DEPTH as usize;
    pub const HARD_MAX_NOTES: usize = 2_000_000;
    pub const HARD_MAX_TEXT_BYTES: usize = 512 * 1024 * 1024;
    pub const HARD_MAX_SPACE_REPEAT: usize = 1_000_000;
    pub const HARD_MAX_REPORT_FEATURES: usize = 16_384;
    pub const HARD_MAX_RETAINED_PARTS: usize = 65_536;
    pub const HARD_MAX_RETAINED_PART_BYTES: usize = 512 * 1024 * 1024;
    pub const HARD_MAX_RETAINED_TOTAL_BYTES: usize = 1024 * 1024 * 1024;

    fn validate(self) -> Result<(), OdfError> {
        for (limit, value, hard_ceiling) in [
            (
                "odf_content_bytes",
                self.max_content_bytes,
                Self::HARD_MAX_CONTENT_BYTES,
            ),
            (
                "odf_styles_bytes",
                self.max_styles_bytes,
                Self::HARD_MAX_STYLES_BYTES,
            ),
            (
                "odf_content_xml_depth",
                self.max_xml_depth,
                Self::HARD_MAX_XML_DEPTH,
            ),
            (
                "odf_content_xml_elements",
                self.max_xml_elements,
                Self::HARD_MAX_XML_ELEMENTS,
            ),
            (
                "odf_content_xml_attributes",
                self.max_xml_attributes,
                Self::HARD_MAX_XML_ATTRIBUTES,
            ),
            (
                "odf_content_xml_attribute_bytes",
                self.max_xml_attribute_bytes,
                Self::HARD_MAX_XML_ATTRIBUTE_BYTES,
            ),
            (
                "odf_content_xml_name_bytes",
                self.max_xml_name_bytes,
                Self::HARD_MAX_XML_NAME_BYTES,
            ),
            (
                "odf_content_paragraphs",
                self.max_paragraphs,
                Self::HARD_MAX_PARAGRAPHS,
            ),
            (
                "odf_content_inline_nodes",
                self.max_inline_nodes,
                Self::HARD_MAX_INLINE_NODES,
            ),
            ("odf_content_lists", self.max_lists, Self::HARD_MAX_LISTS),
            (
                "odf_content_list_depth",
                self.max_list_depth,
                Self::HARD_MAX_LIST_DEPTH,
            ),
            ("odf_content_tables", self.max_tables, Self::HARD_MAX_TABLES),
            (
                "odf_content_table_rows",
                self.max_table_rows,
                Self::HARD_MAX_TABLE_ROWS,
            ),
            (
                "odf_content_table_cells",
                self.max_table_cells,
                Self::HARD_MAX_TABLE_CELLS,
            ),
            (
                "odf_content_table_depth",
                self.max_table_depth,
                Self::HARD_MAX_TABLE_DEPTH,
            ),
            ("odf_content_notes", self.max_notes, Self::HARD_MAX_NOTES),
            (
                "odf_content_text_bytes",
                self.max_text_bytes,
                Self::HARD_MAX_TEXT_BYTES,
            ),
            (
                "odf_content_space_repeat",
                self.max_space_repeat,
                Self::HARD_MAX_SPACE_REPEAT,
            ),
            (
                "odf_content_report_features",
                self.max_report_features,
                Self::HARD_MAX_REPORT_FEATURES,
            ),
            (
                "odf_retained_parts",
                self.max_retained_parts,
                Self::HARD_MAX_RETAINED_PARTS,
            ),
            (
                "odf_retained_part_bytes",
                self.max_retained_part_bytes,
                Self::HARD_MAX_RETAINED_PART_BYTES,
            ),
            (
                "odf_retained_total_bytes",
                self.max_retained_total_bytes,
                Self::HARD_MAX_RETAINED_TOTAL_BYTES,
            ),
        ] {
            if value > hard_ceiling {
                return Err(OdfError::InvalidLimitConfiguration {
                    limit,
                    value,
                    hard_ceiling,
                });
            }
        }
        Ok(())
    }
}

impl Default for OdfImportLimits {
    fn default() -> Self {
        Self {
            max_content_bytes: 128 * 1024 * 1024,
            max_styles_bytes: 64 * 1024 * 1024,
            max_xml_depth: 96,
            max_xml_elements: 1_000_000,
            max_xml_attributes: 3_000_000,
            max_xml_attribute_bytes: 128 * 1024 * 1024,
            max_xml_name_bytes: 1_024,
            max_paragraphs: 250_000,
            max_inline_nodes: 2_000_000,
            max_lists: 250_000,
            max_list_depth: 64,
            max_tables: 100_000,
            max_table_rows: 1_000_000,
            max_table_cells: 4_000_000,
            max_table_depth: 16,
            max_notes: 250_000,
            max_text_bytes: 128 * 1024 * 1024,
            max_space_repeat: 65_536,
            max_report_features: 4_096,
            max_retained_parts: 4_096,
            max_retained_part_bytes: 64 * 1024 * 1024,
            max_retained_total_bytes: 256 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum InlineDraft {
    Text {
        text: String,
        properties: Box<RunProperties>,
        style_ref: Option<String>,
    },
    Tab,
    LineBreak,
    Hyperlink {
        target: HyperlinkTarget,
        inlines: Vec<InlineDraft>,
    },
    BookmarkStart(usize),
    BookmarkEnd(usize),
    NoteReference {
        index: usize,
        kind: NoteKind,
    },
    Drawing(usize),
    AnchoredDrawing(usize),
    Shape(usize),
    Group(usize),
    Field(FieldKind),
    CommentReference(usize),
    TextBox {
        body: String,
        extent: Option<(i64, i64)>,
    },
    FormField(FormControlDraft),
    Revision {
        kind: RevisionKind,
        author: Option<String>,
        date: Option<String>,
        revision_id: Option<String>,
        inlines: Vec<InlineDraft>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct FormControlDraft {
    name: Option<String>,
    kind: FormControlKind,
}

#[derive(Clone, Debug)]
struct OpenListbox {
    id: String,
    name: Option<String>,
    depth: usize,
    entries: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum FormControlKind {
    Text,
    CheckBox { checked: Option<bool> },
    DropDown { entries: Vec<String> },
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct RevisionMeta {
    kind: RevisionKind,
    author: Option<String>,
    date: Option<String>,
    deleted: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenRevision {
    change_id: String,
    meta: RevisionMeta,
    start_index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct LinkDraft {
    depth: usize,
    target: Option<HyperlinkTarget>,
    inlines: Vec<InlineDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct BookmarkDraft {
    name: String,
    paired: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct DrawingDraft {
    part_name: String,
    media_type: String,
    width_emu: Option<i64>,
    height_emu: Option<i64>,
    descr: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct AnchoredDrawingDraft {
    part_name: String,
    media_type: String,
    width_emu: i64,
    height_emu: i64,
    descr: Option<String>,
    horizontal_rel: HorizontalAnchor,
    vertical_rel: VerticalAnchor,
    horizontal_offset_emu: i64,
    vertical_offset_emu: i64,
    horizontal_align: Option<HorizontalAlign>,
    vertical_align: Option<VerticalAlign>,
    relative_height: Option<u32>,
    wrap: WrapMode,
    behind_doc: bool,
    wrap_top_emu: i64,
    wrap_bottom_emu: i64,
    wrap_start_emu: i64,
    wrap_end_emu: i64,
    flip_h: bool,
    flip_v: bool,
    border: Option<(RgbColor, i64)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ShapeDraft {
    geometry: ShapeGeometry,
    horizontal_rel: HorizontalAnchor,
    vertical_rel: VerticalAnchor,
    horizontal_offset_emu: i64,
    vertical_offset_emu: i64,
    relative_height: Option<u32>,
    width_emu: i64,
    height_emu: i64,
    wrap: WrapMode,
    behind_doc: bool,
    fill: Option<Fill>,
    stroke: Option<ResolvedStroke>,
    flip_h: bool,
    flip_v: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct GroupShapeDraft {
    geometry: ShapeGeometry,
    abs_x_emu: i64,
    abs_y_emu: i64,
    width_emu: i64,
    height_emu: i64,
    fill: Option<Fill>,
    stroke: Option<ResolvedStroke>,
    flip_h: bool,
    flip_v: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct GroupPictureDraft {
    abs_x_emu: i64,
    abs_y_emu: i64,
    width_emu: i64,
    height_emu: i64,
    part_name: String,
    media_type: String,
    descr: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum GroupChildDraft {
    Shape(GroupShapeDraft),
    Picture(GroupPictureDraft),
    Group(Vec<GroupChildDraft>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct GroupDraft {
    horizontal_rel: HorizontalAnchor,
    vertical_rel: VerticalAnchor,
    relative_height: Option<u32>,
    wrap: WrapMode,
    behind_doc: bool,
    children: Vec<GroupChildDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum FrameContent {
    Image(DrawingDraft),
    TextBox(TextBoxDraft),
    AnchoredImage(AnchoredDrawingDraft),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TextBoxDraft {
    body: String,
    width_emu: Option<i64>,
    height_emu: Option<i64>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct CommentDraft {
    author: Option<String>,
    date: Option<String>,
    body: String,
}

const MAX_COMMENT_BODY_BYTES: usize = MAX_DESCR_BYTES;

#[derive(Clone, Debug, Eq, PartialEq)]
struct ParagraphDraft {
    depth: usize,
    outline_level: Option<u8>,
    alignment: Option<Alignment>,
    paragraph_properties: ParagraphProperties,
    numbering: Option<ListParagraphDraft>,
    inlines: Vec<InlineDraft>,
    merge_barrier: bool,
    style_ref: Option<String>,
    paragraph_style_ref: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum BlockDraft {
    Paragraph(usize),
    Table(TableDraft),
    Toc(TocDraft),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TocDraft {
    name: Option<String>,
    blocks: Vec<BlockDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenToc {
    depth: usize,
    name: Option<String>,
    start_index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TableDraft {
    columns: usize,
    column_widths: Vec<Option<i32>>,
    alignment: Option<Alignment>,
    width: Option<TableWidth>,
    rows: Vec<TableRowDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TableRowDraft {
    header: bool,
    height: RowHeight,
    slots: Vec<TableSlotDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(clippy::large_enum_variant)]
enum TableSlotDraft {
    Cell(TableCellDraft),
    Covered,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TableCellDraft {
    column_span: u32,
    row_span: u32,
    shading_fill: Option<RgbColor>,
    vertical_alignment: Option<CellVerticalAlignment>,
    borders: TableBorders,
    margins: CellMargins,
    blocks: Vec<BlockDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct NoteDraft {
    kind: NoteKind,
    blocks: Vec<BlockDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SuspendedInlineContext {
    paragraph: ParagraphDraft,
    active_link: Option<LinkDraft>,
    active_run_properties: RunProperties,
    open_spans: Vec<OpenSpan>,
    open_lists: Vec<OpenList>,
    open_list_items: Vec<OpenListItem>,
    open_bookmarks: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenNote {
    depth: usize,
    body_depth: Option<usize>,
    body_seen: bool,
    citation_depth: Option<usize>,
    citation_has_text: bool,
    kind: NoteKind,
    blocks: Vec<BlockDraft>,
    table_stack_len: usize,
    outer: SuspendedInlineContext,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenTable {
    depth: usize,
    columns: usize,
    alignment: Option<Alignment>,
    width: Option<TableWidth>,
    column_widths: Vec<Option<i32>>,
    rows: Vec<TableRowDraft>,
    row_container_depth: Option<usize>,
    row_container_header: bool,
    current_row: Option<OpenTableRow>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenTableRow {
    depth: usize,
    repeat: usize,
    header: bool,
    height: RowHeight,
    slots: Vec<TableSlotDraft>,
    current_cell: Option<OpenTableCell>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenTableCell {
    depth: usize,
    repeat: usize,
    column_span: u32,
    row_span: u32,
    shading_fill: Option<RgbColor>,
    vertical_alignment: Option<CellVerticalAlignment>,
    borders: TableBorders,
    margins: CellMargins,
    blocks: Vec<BlockDraft>,
}

type TableCoordinate = (usize, usize);
type TableOwners = BTreeMap<TableCoordinate, TableCoordinate>;

#[derive(Clone, Debug, Eq, PartialEq)]
struct ListParagraphDraft {
    instance: usize,
    level: u8,
    style_name: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenList {
    depth: usize,
    instance: usize,
    level: u8,
    style_name: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenListItem {
    depth: usize,
    first_paragraph: bool,
}

impl ParagraphDraft {
    fn push_text(&mut self, value: &str, properties: &RunProperties) {
        if value.is_empty() {
            return;
        }
        let style_ref = self.style_ref.clone();
        if self.merge_barrier {
            self.merge_barrier = false;
            self.inlines.push(InlineDraft::Text {
                text: value.to_owned(),
                properties: Box::new(properties.clone()),
                style_ref,
            });
            return;
        }
        push_text_draft(&mut self.inlines, value, properties, style_ref.as_deref());
    }
}

fn push_text_draft(
    inlines: &mut Vec<InlineDraft>,
    value: &str,
    properties: &RunProperties,
    style_ref: Option<&str>,
) {
    if value.is_empty() {
        return;
    }
    if let Some(InlineDraft::Text {
        text: previous,
        properties: previous_properties,
        style_ref: previous_ref,
    }) = inlines.last_mut()
        && previous_properties.as_ref() == properties
        && previous_ref.as_deref() == style_ref
    {
        previous.push_str(value);
    } else {
        inlines.push(InlineDraft::Text {
            text: value.to_owned(),
            properties: Box::new(properties.clone()),
            style_ref: style_ref.map(str::to_owned),
        });
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum StyleFamily {
    Paragraph,
    Text,
    TableColumn,
    TableCell,
    TableRow,
    Table,
    Graphic,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct OdfStyle {
    family: Option<StyleFamily>,
    parent: Option<String>,
    named: bool,
    style_name: Option<String>,
    alignment: Option<Alignment>,
    run_properties: RunProperties,
    paragraph_properties: ParagraphProperties,
    column_width_twips: Option<i32>,
    cell_shading_fill: Option<RgbColor>,
    cell_vertical_alignment: Option<CellVerticalAlignment>,
    cell_borders: TableBorders,
    cell_margins: CellMargins,
    row_height: RowHeight,
    table_alignment: Option<Alignment>,
    table_width: Option<TableWidth>,
    graphic_wrap: Option<String>,
    graphic_run_through: Option<String>,
    graphic_margin_top: Option<i64>,
    graphic_margin_bottom: Option<i64>,
    graphic_margin_left: Option<i64>,
    graphic_margin_right: Option<i64>,
    graphic_fill: Option<String>,
    graphic_fill_color: Option<RgbColor>,
    graphic_fill_gradient_name: Option<String>,
    graphic_stroke: Option<String>,
    graphic_stroke_color: Option<RgbColor>,
    graphic_stroke_width: Option<i64>,
    graphic_stroke_dash_name: Option<String>,
    graphic_horizontal_pos: Option<String>,
    graphic_vertical_pos: Option<String>,
    graphic_horizontal_rel: Option<String>,
    graphic_vertical_rel: Option<String>,
    graphic_mirror: Option<String>,
    graphic_border: Option<(RgbColor, i64)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenStyle {
    depth: usize,
    name: String,
    style: OdfStyle,
    is_default: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OdfListLevel {
    level: u8,
    num_fmt: NumberFormat,
    lvl_text: String,
    start: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenListStyle {
    depth: usize,
    name: String,
    levels: BTreeMap<u8, OdfListLevel>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenSpan {
    depth: usize,
    previous_properties: RunProperties,
    previous_style_ref: Option<String>,
}

#[derive(Debug)]
struct Reporter {
    counts: BTreeMap<(String, ModelOutcome, RetentionOutcome), u32>,
    overflow: u32,
    max_features: usize,
}

impl Reporter {
    fn new(max_features: usize) -> Self {
        Self {
            counts: BTreeMap::new(),
            overflow: 0,
            max_features,
        }
    }

    fn report(&mut self, feature: String, outcome: ModelOutcome) {
        self.report_with_retention(feature, outcome, RetentionOutcome::NotRetained);
    }

    fn report_with_retention(
        &mut self,
        feature: String,
        outcome: ModelOutcome,
        retention: RetentionOutcome,
    ) {
        let key = (feature, outcome, retention);
        if let Some(count) = self.counts.get_mut(&key) {
            *count = count.saturating_add(1);
        } else if self.counts.len() < self.max_features {
            self.counts.insert(key, 1);
        } else {
            self.overflow = self.overflow.saturating_add(1);
        }
    }

    fn finish(self) -> CompatibilityReport {
        let mut entries = self
            .counts
            .into_iter()
            .map(
                |((feature, model_outcome, retention_outcome), occurrences)| CompatibilityEntry {
                    feature,
                    occurrences,
                    model_outcome,
                    retention_outcome,
                },
            )
            .collect::<Vec<_>>();
        if self.overflow != 0 {
            entries.push(CompatibilityEntry {
                feature: "odf.report.overflow".to_owned(),
                occurrences: self.overflow,
                model_outcome: ModelOutcome::Omitted,
                retention_outcome: RetentionOutcome::NotRetained,
            });
        }
        entries.sort_by(|left, right| {
            left.feature
                .cmp(&right.feature)
                .then_with(|| left.model_outcome.cmp(&right.model_outcome))
                .then_with(|| left.retention_outcome.cmp(&right.retention_outcome))
        });
        CompatibilityReport { entries }
    }
}

type AutomaticStyles = BTreeMap<(StyleFamily, String), OdfStyle>;
type ListStyles = BTreeMap<String, BTreeMap<u8, OdfListLevel>>;
type DefaultStyles = BTreeMap<StyleFamily, OdfStyle>;
type Gradients = BTreeMap<String, OdfGradient>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct OdfGradient {
    kind: OdfGradientKind,
    start_color: RgbColor,
    end_color: RgbColor,
    angle_tenths: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OdfGradientKind {
    Linear,
    Radial,
}

type DashDefs = BTreeMap<String, OdfDashDef>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct OdfDashDef {
    round: bool,
    dots1: u32,
    dots1_len_emu: i64,
    dots2: u32,
    dots2_len_emu: i64,
    distance_emu: i64,
}

pub(crate) struct DashCanonical {
    pub round: bool,
    pub dots1: u32,
    pub dots1_len_emu: i64,
    pub dots2: u32,
    pub dots2_len_emu: i64,
    pub distance_emu: i64,
}

const DASH_DOT_LEN: i64 = 36_000;
const DASH_MID_LEN: i64 = 144_000;
const DASH_LONG_LEN: i64 = 288_000;
const DASH_GAP: i64 = 108_000;
const DASH_SYS_GAP: i64 = 72_000;

pub(crate) fn dash_canonical(style: DashStyle) -> Option<DashCanonical> {
    let make = |round, dots1, dots1_len_emu, dots2, dots2_len_emu, distance_emu| {
        Some(DashCanonical {
            round,
            dots1,
            dots1_len_emu,
            dots2,
            dots2_len_emu,
            distance_emu,
        })
    };
    match style {
        DashStyle::Solid => None,
        DashStyle::Dot => make(true, 1, DASH_DOT_LEN, 0, 0, DASH_GAP),
        DashStyle::Dash => make(false, 1, DASH_MID_LEN, 0, 0, DASH_GAP),
        DashStyle::LargeDash => make(false, 1, DASH_LONG_LEN, 0, 0, DASH_GAP),
        DashStyle::DashDot => make(false, 1, DASH_MID_LEN, 1, DASH_DOT_LEN, DASH_GAP),
        DashStyle::LargeDashDot => make(false, 1, DASH_LONG_LEN, 1, DASH_DOT_LEN, DASH_GAP),
        DashStyle::LargeDashDotDot => make(false, 1, DASH_LONG_LEN, 2, DASH_DOT_LEN, DASH_GAP),
        DashStyle::SystemDash => make(false, 1, DASH_MID_LEN, 0, 0, DASH_SYS_GAP),
        DashStyle::SystemDot => make(true, 1, DASH_DOT_LEN, 0, 0, DASH_SYS_GAP),
        DashStyle::SystemDashDot => make(false, 1, DASH_MID_LEN, 1, DASH_DOT_LEN, DASH_SYS_GAP),
        DashStyle::SystemDashDotDot => make(false, 1, DASH_MID_LEN, 2, DASH_DOT_LEN, DASH_SYS_GAP),
    }
}

const NON_SOLID_DASH_STYLES: [DashStyle; 10] = [
    DashStyle::Dot,
    DashStyle::Dash,
    DashStyle::LargeDash,
    DashStyle::DashDot,
    DashStyle::LargeDashDot,
    DashStyle::LargeDashDotDot,
    DashStyle::SystemDash,
    DashStyle::SystemDot,
    DashStyle::SystemDashDot,
    DashStyle::SystemDashDotDot,
];

fn dash_style_from_def(def: &OdfDashDef) -> DashStyle {
    for style in NON_SOLID_DASH_STYLES {
        let matches = dash_canonical(style).is_some_and(|canonical| {
            canonical.round == def.round
                && canonical.dots1 == def.dots1
                && canonical.dots1_len_emu == def.dots1_len_emu
                && canonical.dots2 == def.dots2
                && canonical.dots2_len_emu == def.dots2_len_emu
                && canonical.distance_emu == def.distance_emu
        });
        if matches {
            return style;
        }
    }
    if def.dots2 > 0 {
        DashStyle::DashDot
    } else if def.dots1_len_emu <= DASH_DOT_LEN {
        DashStyle::Dot
    } else {
        DashStyle::Dash
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct StyleCatalog {
    automatic: AutomaticStyles,
    lists: ListStyles,
    defaults: DefaultStyles,
    gradients: Gradients,
    dashes: DashDefs,
}

#[allow(clippy::too_many_arguments)]
fn parse_style_catalog(
    content: &[u8],
    styles_part: Option<&[u8]>,
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<StyleCatalog, OdfError> {
    let mut catalog = if let Some(styles_part) = styles_part {
        parse_style_document(
            styles_part,
            b"document-styles",
            true,
            expected_version,
            limits,
            cancellation,
            reporter,
        )?
    } else {
        StyleCatalog::default()
    };
    let content_styles = parse_style_document(
        content,
        b"document-content",
        false,
        expected_version,
        limits,
        cancellation,
        reporter,
    )?;
    for (key, style) in content_styles.automatic {
        if catalog.automatic.insert(key, style).is_some() {
            reporter.report("odf.style.shadowed".to_owned(), ModelOutcome::Degraded);
        }
    }
    for (name, list_style) in content_styles.lists {
        if catalog.lists.insert(name, list_style).is_some() {
            reporter.report("odf.list-style.shadowed".to_owned(), ModelOutcome::Degraded);
        }
    }
    for (name, gradient) in content_styles.gradients {
        if catalog.gradients.insert(name, gradient).is_some() {
            reporter.report(
                "odf.draw.gradient-shadowed".to_owned(),
                ModelOutcome::Degraded,
            );
        }
    }
    for (name, dash) in content_styles.dashes {
        if catalog.dashes.insert(name, dash).is_some() {
            reporter.report(
                "odf.draw.stroke-dash-shadowed".to_owned(),
                ModelOutcome::Degraded,
            );
        }
    }
    for (family, default) in content_styles.defaults {
        catalog.defaults.entry(family).or_insert(default);
    }
    catalog.automatic = resolve_style_inheritance(&catalog.automatic, limits, reporter)?;
    Ok(catalog)
}

#[allow(clippy::too_many_arguments)]
fn parse_style_document(
    bytes: &[u8],
    expected_root: &[u8],
    include_common_styles: bool,
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<StyleCatalog, OdfError> {
    let mut reader = NsReader::from_reader(bytes);
    reader
        .resolver_mut()
        .set_max_declarations_per_element(MAX_NAMESPACE_DECLARATIONS_PER_ELEMENT);
    let mut buffer = Vec::new();
    let mut depth = 0_usize;
    let mut elements = 0_usize;
    let mut attributes = 0_usize;
    let mut attribute_bytes = 0_usize;
    let mut style_container_depth = None;
    let mut automatic_seen = false;
    let mut common_seen = false;
    let mut root_seen = false;
    let mut root_closed = false;
    let mut open_style: Option<OpenStyle> = None;
    let mut open_list_style: Option<OpenListStyle> = None;
    let mut styles = AutomaticStyles::new();
    let mut list_styles = ListStyles::new();
    let mut defaults = DefaultStyles::new();
    let mut gradients = Gradients::new();
    let mut dashes = DashDefs::new();
    let mut common_container = false;

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                depth = depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_xml_depth", depth, limits.max_xml_depth)?;
                elements = checked_increment(elements)?;
                enforce(
                    "odf_content_xml_elements",
                    elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(&reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                }
                if depth == 1 {
                    if root_seen
                        || root_closed
                        || !is_name(&name, NamespaceKind::Office, expected_root)
                    {
                        return Err(OdfError::MalformedContent);
                    }
                    root_seen = true;
                    if read_version(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                        reporter,
                    )? != expected_version
                    {
                        return Err(OdfError::ManifestMismatch);
                    }
                } else if depth == 2 && is_name(&name, NamespaceKind::Office, b"automatic-styles") {
                    if automatic_seen {
                        return Err(OdfError::MalformedContent);
                    }
                    automatic_seen = true;
                    style_container_depth = Some(depth);
                    common_container = false;
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if depth == 2
                    && include_common_styles
                    && is_name(&name, NamespaceKind::Office, b"styles")
                {
                    if common_seen {
                        return Err(OdfError::MalformedContent);
                    }
                    common_seen = true;
                    style_container_depth = Some(depth);
                    common_container = true;
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if style_container_depth.is_some() {
                    process_style_element(
                        &reader,
                        &element,
                        &name,
                        depth,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &mut open_style,
                        &mut styles,
                        &mut defaults,
                        &mut open_list_style,
                        &mut list_styles,
                        &mut gradients,
                        &mut dashes,
                        common_container,
                        false,
                        reporter,
                    )?;
                } else {
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                }
            }
            Event::Empty(element) => {
                elements = checked_increment(elements)?;
                enforce(
                    "odf_content_xml_elements",
                    elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(&reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                }
                let event_depth = depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                if event_depth == 1 {
                    return Err(OdfError::MalformedContent);
                } else if event_depth == 2
                    && is_name(&name, NamespaceKind::Office, b"automatic-styles")
                {
                    if automatic_seen {
                        return Err(OdfError::MalformedContent);
                    }
                    automatic_seen = true;
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if event_depth == 2
                    && include_common_styles
                    && is_name(&name, NamespaceKind::Office, b"styles")
                {
                    if common_seen {
                        return Err(OdfError::MalformedContent);
                    }
                    common_seen = true;
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if style_container_depth.is_some() {
                    process_style_element(
                        &reader,
                        &element,
                        &name,
                        event_depth,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &mut open_style,
                        &mut styles,
                        &mut defaults,
                        &mut open_list_style,
                        &mut list_styles,
                        &mut gradients,
                        &mut dashes,
                        common_container,
                        true,
                        reporter,
                    )?;
                } else {
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                }
            }
            Event::End(element) => {
                if open_style
                    .as_ref()
                    .is_some_and(|style: &OpenStyle| style.depth == depth)
                {
                    finish_style(&mut open_style, &mut styles, &mut defaults, reporter)?;
                }
                if open_list_style
                    .as_ref()
                    .is_some_and(|style: &OpenListStyle| style.depth == depth)
                {
                    finish_list_style(&mut open_list_style, &mut list_styles)?;
                }
                if style_container_depth == Some(depth) {
                    style_container_depth = None;
                    common_container = false;
                }
                if depth == 1 {
                    if element.local_name().as_ref() != expected_root {
                        return Err(OdfError::MalformedContent);
                    }
                    root_closed = true;
                }
                depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
            }
            Event::Text(text) if style_container_depth.is_some() => {
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                if !value.trim().is_empty() {
                    return Err(OdfError::MalformedContent);
                }
            }
            Event::CData(text) => {
                let non_whitespace = !text
                    .decode()
                    .map_err(|_| OdfError::MalformedContent)?
                    .trim()
                    .is_empty();
                if style_container_depth.is_some() && non_whitespace {
                    return Err(OdfError::MalformedContent);
                }
            }
            _ => {}
        }
        buffer.clear();
    }
    if !root_seen
        || !root_closed
        || depth != 0
        || style_container_depth.is_some()
        || open_style.is_some()
        || open_list_style.is_some()
    {
        return Err(OdfError::MalformedContent);
    }
    Ok(StyleCatalog {
        automatic: styles,
        lists: list_styles,
        defaults,
        gradients,
        dashes,
    })
}

fn resolve_style_inheritance(
    raw: &AutomaticStyles,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<AutomaticStyles, OdfError> {
    let mut resolved = AutomaticStyles::new();
    let mut visiting = BTreeSet::new();
    for key in raw.keys() {
        resolve_style(key, raw, &mut resolved, &mut visiting, 0, limits, reporter)?;
    }
    Ok(resolved)
}

#[allow(clippy::too_many_arguments)]
fn resolve_style(
    key: &(StyleFamily, String),
    raw: &AutomaticStyles,
    resolved: &mut AutomaticStyles,
    visiting: &mut BTreeSet<(StyleFamily, String)>,
    depth: usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<OdfStyle, OdfError> {
    if let Some(style) = resolved.get(key) {
        return Ok(style.clone());
    }
    enforce("odf_style_inheritance_depth", depth, limits.max_xml_depth)?;
    let mut style = raw.get(key).cloned().ok_or(OdfError::MalformedContent)?;
    if !visiting.insert(key.clone()) {
        reporter.report(
            "odf.style.inheritance-cycle".to_owned(),
            ModelOutcome::Degraded,
        );
        style.parent = None;
        return Ok(style);
    }
    if let Some(parent_name) = style.parent.clone() {
        let parent_key = (key.0, parent_name);
        if raw.contains_key(&parent_key) {
            let mut inherited = resolve_style(
                &parent_key,
                raw,
                resolved,
                visiting,
                depth + 1,
                limits,
                reporter,
            )?;
            if style.alignment.is_some() {
                inherited.alignment = style.alignment;
            }
            merge_run_properties(&mut inherited.run_properties, &style.run_properties);
            merge_paragraph_properties(
                &mut inherited.paragraph_properties,
                &style.paragraph_properties,
            );
            if style.column_width_twips.is_some() {
                inherited.column_width_twips = style.column_width_twips;
            }
            if style.cell_shading_fill.is_some() {
                inherited.cell_shading_fill = style.cell_shading_fill;
            }
            if style.cell_vertical_alignment.is_some() {
                inherited.cell_vertical_alignment = style.cell_vertical_alignment;
            }
            if style.cell_borders != TableBorders::default() {
                inherited.cell_borders = style.cell_borders.clone();
            }
            if style.cell_margins.top_twips.is_some() {
                inherited.cell_margins.top_twips = style.cell_margins.top_twips;
            }
            if style.cell_margins.start_twips.is_some() {
                inherited.cell_margins.start_twips = style.cell_margins.start_twips;
            }
            if style.cell_margins.bottom_twips.is_some() {
                inherited.cell_margins.bottom_twips = style.cell_margins.bottom_twips;
            }
            if style.cell_margins.end_twips.is_some() {
                inherited.cell_margins.end_twips = style.cell_margins.end_twips;
            }
            if style.row_height != RowHeight::default() {
                inherited.row_height = style.row_height;
            }
            if style.graphic_wrap.is_some() {
                inherited.graphic_wrap = style.graphic_wrap.clone();
            }
            if style.graphic_run_through.is_some() {
                inherited.graphic_run_through = style.graphic_run_through.clone();
            }
            if style.graphic_margin_top.is_some() {
                inherited.graphic_margin_top = style.graphic_margin_top;
            }
            if style.graphic_margin_bottom.is_some() {
                inherited.graphic_margin_bottom = style.graphic_margin_bottom;
            }
            if style.graphic_margin_left.is_some() {
                inherited.graphic_margin_left = style.graphic_margin_left;
            }
            if style.graphic_margin_right.is_some() {
                inherited.graphic_margin_right = style.graphic_margin_right;
            }
            if style.graphic_fill.is_some() {
                inherited.graphic_fill = style.graphic_fill.clone();
            }
            if style.graphic_fill_color.is_some() {
                inherited.graphic_fill_color = style.graphic_fill_color;
            }
            if style.graphic_fill_gradient_name.is_some() {
                inherited.graphic_fill_gradient_name = style.graphic_fill_gradient_name.clone();
            }
            if style.graphic_stroke.is_some() {
                inherited.graphic_stroke = style.graphic_stroke.clone();
            }
            if style.graphic_stroke_dash_name.is_some() {
                inherited.graphic_stroke_dash_name = style.graphic_stroke_dash_name.clone();
            }
            if style.graphic_stroke_color.is_some() {
                inherited.graphic_stroke_color = style.graphic_stroke_color;
            }
            if style.graphic_stroke_width.is_some() {
                inherited.graphic_stroke_width = style.graphic_stroke_width;
            }
            if style.graphic_horizontal_pos.is_some() {
                inherited.graphic_horizontal_pos = style.graphic_horizontal_pos.clone();
            }
            if style.graphic_vertical_pos.is_some() {
                inherited.graphic_vertical_pos = style.graphic_vertical_pos.clone();
            }
            if style.graphic_horizontal_rel.is_some() {
                inherited.graphic_horizontal_rel = style.graphic_horizontal_rel.clone();
            }
            if style.graphic_vertical_rel.is_some() {
                inherited.graphic_vertical_rel = style.graphic_vertical_rel.clone();
            }
            inherited.family = style.family;
            inherited.named = style.named;
            inherited.style_name = style.style_name.clone();
            inherited.parent = None;
            style = inherited;
        } else {
            reporter.report(
                "odf.style.unresolved-parent".to_owned(),
                ModelOutcome::Degraded,
            );
            style.parent = None;
        }
    }
    visiting.remove(key);
    resolved.insert(key.clone(), style.clone());
    Ok(style)
}

#[allow(clippy::too_many_arguments)]
fn process_style_element(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_style: &mut Option<OpenStyle>,
    styles: &mut AutomaticStyles,
    defaults: &mut DefaultStyles,
    open_list_style: &mut Option<OpenListStyle>,
    list_styles: &mut ListStyles,
    gradients: &mut Gradients,
    dashes: &mut DashDefs,
    common_container: bool,
    empty: bool,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if depth == 3 && is_name(name, NamespaceKind::Draw, b"stroke-dash") {
        read_draw_stroke_dash(
            reader,
            element,
            limits,
            attributes,
            attribute_bytes,
            dashes,
            reporter,
        )?;
    } else if depth == 3 && is_name(name, NamespaceKind::Draw, b"gradient") {
        read_draw_gradient(
            reader,
            element,
            limits,
            attributes,
            attribute_bytes,
            gradients,
            reporter,
        )?;
    } else if depth == 3 && is_name(name, NamespaceKind::Style, b"style") {
        if open_style.is_some() || open_list_style.is_some() {
            return Err(OdfError::MalformedContent);
        }
        *open_style = Some(read_style_header(
            reader,
            element,
            depth,
            common_container,
            limits,
            attributes,
            attribute_bytes,
            reporter,
        )?);
        if empty {
            finish_style(open_style, styles, defaults, reporter)?;
        }
    } else if depth == 3 && is_name(name, NamespaceKind::Style, b"default-style") {
        if !common_container {
            count_and_report_attributes(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?;
            reporter.report(
                "odf.style.default-style.placement".to_owned(),
                ModelOutcome::Degraded,
            );
            return Ok(());
        }
        if open_style.is_some() || open_list_style.is_some() {
            return Err(OdfError::MalformedContent);
        }
        *open_style = Some(read_default_style_header(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            reporter,
        )?);
        if empty {
            finish_style(open_style, styles, defaults, reporter)?;
        }
    } else if depth == 3 && is_name(name, NamespaceKind::Text, b"list-style") {
        if open_style.is_some() || open_list_style.is_some() {
            return Err(OdfError::MalformedContent);
        }
        *open_list_style = Some(read_list_style_header(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            reporter,
        )?);
        if empty {
            finish_list_style(open_list_style, list_styles)?;
        }
    } else if let Some(list_style) = open_list_style {
        if depth == list_style.depth + 1
            && (is_name(name, NamespaceKind::Text, b"list-level-style-bullet")
                || is_name(name, NamespaceKind::Text, b"list-level-style-number"))
        {
            let level = read_list_level(
                reader,
                element,
                name,
                limits,
                attributes,
                attribute_bytes,
                reporter,
            )?;
            if list_style.levels.insert(level.level, level).is_some() {
                return Err(OdfError::MalformedContent);
            }
        } else {
            count_and_report_attributes(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?;
            reporter.report(feature("element", name), ModelOutcome::Degraded);
        }
    } else if let Some(style) = open_style {
        if depth != style.depth + 1 {
            count_and_report_attributes(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?;
            reporter.report(feature("element", name), ModelOutcome::Degraded);
            return Ok(());
        }
        if is_name(name, NamespaceKind::Style, b"text-properties") {
            read_text_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"paragraph-properties") {
            read_paragraph_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"table-column-properties") {
            read_table_column_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"table-cell-properties") {
            read_table_cell_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"table-row-properties") {
            read_table_row_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"table-properties") {
            read_table_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"graphic-properties") {
            read_graphic_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else {
            count_and_report_attributes(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?;
            reporter.report(feature("element", name), ModelOutcome::Degraded);
        }
    } else {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(feature("element", name), ModelOutcome::Degraded);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_list_style_header(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<OpenListStyle, OdfError> {
    let mut style_name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Style && local.as_ref() == b"name" {
            if style_name.is_some() {
                return Err(OdfError::MalformedContent);
            }
            style_name = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let name = style_name.ok_or(OdfError::MalformedContent)?;
    if name.is_empty() {
        return Err(OdfError::MalformedContent);
    }
    Ok(OpenListStyle {
        depth,
        name,
        levels: BTreeMap::new(),
    })
}

#[allow(clippy::too_many_arguments)]
fn read_list_level(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    element_name: &ResolvedName,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<OdfListLevel, OdfError> {
    let bullet = element_name.local == b"list-level-style-bullet";
    let mut source_level = None;
    let mut bullet_char = None;
    let mut num_format = None;
    let mut prefix = String::new();
    let mut suffix = String::new();
    let mut start = 1_u16;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let namespace = namespace_kind(&namespace);
        match (namespace, local.as_ref()) {
            (NamespaceKind::Text, b"level") => {
                if source_level.is_some() {
                    return Err(OdfError::MalformedContent);
                }
                source_level = Some(
                    decode_attribute(&attribute)?
                        .parse::<u16>()
                        .map_err(|_| OdfError::MalformedContent)?,
                );
            }
            (NamespaceKind::Text, b"bullet-char") if bullet => {
                bullet_char = Some(decode_attribute(&attribute)?);
            }
            (NamespaceKind::Style, b"num-format") if !bullet => {
                num_format = Some(decode_attribute(&attribute)?);
            }
            (NamespaceKind::Style, b"num-prefix") if !bullet => {
                prefix = decode_attribute(&attribute)?;
            }
            (NamespaceKind::Style, b"num-suffix") if !bullet => {
                suffix = decode_attribute(&attribute)?;
            }
            (NamespaceKind::Text, b"start-value") if !bullet => {
                let value = decode_attribute(&attribute)?;
                start = value
                    .parse::<u16>()
                    .map_err(|_| OdfError::MalformedContent)?
                    .min(32_767);
            }
            _ if !is_namespace_declaration(&attribute) => reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            ),
            _ => {}
        }
    }
    let source_level = source_level.ok_or(OdfError::MalformedContent)?;
    if source_level == 0 || source_level > u16::from(u8::MAX) + 1 {
        return Err(OdfError::MalformedContent);
    }
    let level = u8::try_from(source_level - 1).map_err(|_| OdfError::MalformedContent)?;
    let (num_fmt, lvl_text) = if bullet {
        let glyph = bullet_char.ok_or(OdfError::MalformedContent)?;
        if glyph.is_empty() || glyph.len() > 255 {
            return Err(OdfError::MalformedContent);
        }
        (NumberFormat::Bullet, glyph)
    } else {
        let format = match num_format.as_deref().unwrap_or("1") {
            "1" => NumberFormat::Decimal,
            "a" => NumberFormat::LowerLetter,
            "A" => NumberFormat::UpperLetter,
            "i" => NumberFormat::LowerRoman,
            "I" => NumberFormat::UpperRoman,
            _ => {
                reporter.report(
                    "odf.list-style.number-format".to_owned(),
                    ModelOutcome::Degraded,
                );
                NumberFormat::Decimal
            }
        };
        let template = format!("{prefix}%{}{suffix}", u16::from(level) + 1);
        if template.len() > 255 {
            return Err(OdfError::MalformedContent);
        }
        (format, template)
    };
    Ok(OdfListLevel {
        level,
        num_fmt,
        lvl_text,
        start,
    })
}

fn finish_list_style(
    open_list_style: &mut Option<OpenListStyle>,
    list_styles: &mut ListStyles,
) -> Result<(), OdfError> {
    let style = open_list_style.take().ok_or(OdfError::MalformedContent)?;
    if list_styles.insert(style.name, style.levels).is_some() {
        return Err(OdfError::MalformedContent);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_style_header(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    common_container: bool,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<OpenStyle, OdfError> {
    let mut name = None;
    let mut family = None;
    let mut family_seen = false;
    let mut parent = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Style && local.as_ref() == b"name" {
            if name.is_some() {
                return Err(OdfError::MalformedContent);
            }
            name = Some(decode_attribute(&attribute)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Style && local.as_ref() == b"family"
        {
            if family_seen {
                return Err(OdfError::MalformedContent);
            }
            family_seen = true;
            family = match decode_attribute(&attribute)?.as_str() {
                "paragraph" => Some(StyleFamily::Paragraph),
                "text" => Some(StyleFamily::Text),
                "table-column" => Some(StyleFamily::TableColumn),
                "table-cell" => Some(StyleFamily::TableCell),
                "table-row" => Some(StyleFamily::TableRow),
                "table" => Some(StyleFamily::Table),
                "graphic" => Some(StyleFamily::Graphic),
                _ => {
                    reporter.report(
                        "odf.style.unsupported-family".to_owned(),
                        ModelOutcome::Omitted,
                    );
                    None
                }
            };
        } else if namespace_kind(&namespace) == NamespaceKind::Style
            && local.as_ref() == b"parent-style-name"
        {
            if parent.is_some() {
                return Err(OdfError::MalformedContent);
            }
            parent = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let name = name.ok_or(OdfError::MalformedContent)?;
    if name.is_empty() {
        return Err(OdfError::MalformedContent);
    }
    if !family_seen {
        return Err(OdfError::MalformedContent);
    }
    Ok(OpenStyle {
        depth,
        name: name.clone(),
        style: OdfStyle {
            family,
            parent,
            named: common_container,
            style_name: Some(name),
            ..OdfStyle::default()
        },
        is_default: false,
    })
}

fn read_default_style_header(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<OpenStyle, OdfError> {
    let mut family = None;
    let mut family_seen = false;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Style && local.as_ref() == b"family" {
            if family_seen {
                return Err(OdfError::MalformedContent);
            }
            family_seen = true;
            family = match decode_attribute(&attribute)?.as_str() {
                "paragraph" => Some(StyleFamily::Paragraph),
                "text" => Some(StyleFamily::Text),
                "table-column" => Some(StyleFamily::TableColumn),
                "table-cell" => Some(StyleFamily::TableCell),
                "table-row" => Some(StyleFamily::TableRow),
                "table" => Some(StyleFamily::Table),
                "graphic" => Some(StyleFamily::Graphic),
                _ => None,
            };
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(OpenStyle {
        depth,
        name: String::new(),
        style: OdfStyle {
            family,
            parent: None,
            ..OdfStyle::default()
        },
        is_default: true,
    })
}

fn finish_style(
    open_style: &mut Option<OpenStyle>,
    styles: &mut AutomaticStyles,
    defaults: &mut DefaultStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let style = open_style.take().ok_or(OdfError::MalformedContent)?;
    let Some(family) = style.style.family else {
        return Ok(());
    };
    if style.is_default {
        if let std::collections::btree_map::Entry::Vacant(entry) = defaults.entry(family) {
            entry.insert(style.style);
        } else {
            reporter.report(
                "odf.style.default-style.shadowed".to_owned(),
                ModelOutcome::Degraded,
            );
        }
        return Ok(());
    }
    if styles.insert((family, style.name), style.style).is_some() {
        return Err(OdfError::MalformedContent);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_text_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::Text) && !style.is_default {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.text-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Fo, b"font-weight") => {
                style.style.run_properties.bold = parse_toggle(&value, "bold", "normal");
                style.style.run_properties.bold.is_some()
            }
            (NamespaceKind::Fo, b"font-style") => {
                style.style.run_properties.italic = parse_toggle(&value, "italic", "normal");
                style.style.run_properties.italic.is_some()
            }
            (NamespaceKind::Style, b"text-underline-style") => {
                style.style.run_properties.underline = parse_toggle(&value, "solid", "none");
                style.style.run_properties.underline.is_some()
            }
            (NamespaceKind::Style, b"text-line-through-style") => {
                style.style.run_properties.strike = parse_toggle(&value, "solid", "none");
                style.style.run_properties.strike.is_some()
            }
            (NamespaceKind::Fo, b"color") => {
                style.style.run_properties.color = parse_rgb_color(&value).map(Color::Rgb);
                style.style.run_properties.color.is_some()
            }
            (NamespaceKind::Fo, b"font-size") => {
                style.style.run_properties.size_half_points = parse_half_points(&value);
                style.style.run_properties.size_half_points.is_some()
            }
            (NamespaceKind::Fo, b"font-family") => {
                if value.is_empty() || value.len() > 255 {
                    false
                } else {
                    style.style.run_properties.font_ref = Some(FontRef::Named(FontName {
                        name: value.clone(),
                    }));
                    true
                }
            }
            (NamespaceKind::Style, b"text-position") => match parse_text_position(&value) {
                Some(alignment) => {
                    style.style.run_properties.vertical_alignment = Some(alignment);
                    true
                }
                None => false,
            },
            (NamespaceKind::Fo, b"text-transform") => match value.trim() {
                "uppercase" => {
                    style.style.run_properties.all_caps = Some(true);
                    true
                }
                "none" => {
                    style.style.run_properties.all_caps = Some(false);
                    true
                }
                _ => false,
            },
            (NamespaceKind::Fo, b"font-variant") => match value.trim() {
                "small-caps" => {
                    style.style.run_properties.small_caps = Some(true);
                    true
                }
                "normal" => {
                    style.style.run_properties.small_caps = Some(false);
                    true
                }
                _ => false,
            },
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_paragraph_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::Paragraph) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.paragraph-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let paragraph = &mut style.style.paragraph_properties;
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Fo, b"text-align") => {
                style.style.alignment = match value.as_str() {
                    "start" => Some(Alignment::Start),
                    "end" => Some(Alignment::End),
                    "center" => Some(Alignment::Center),
                    "justify" => Some(Alignment::Justify),
                    _ => None,
                };
                style.style.alignment.is_some()
            }
            (NamespaceKind::Fo, b"margin-left") => {
                set_indent_field(paragraph, |indent| &mut indent.start_twips, &value)
            }
            (NamespaceKind::Fo, b"margin-right") => {
                set_indent_field(paragraph, |indent| &mut indent.end_twips, &value)
            }
            (NamespaceKind::Fo, b"text-indent") => match parse_length_to_twips(&value) {
                Some(twips) => {
                    let indent = paragraph.indentation.get_or_insert_with(Default::default);
                    if twips < 0 {
                        indent.hanging_twips = Some(-twips);
                    } else {
                        indent.first_line_twips = Some(twips);
                    }
                    true
                }
                None => false,
            },
            (NamespaceKind::Fo, b"margin-top") => {
                set_spacing_field(paragraph, |spacing| &mut spacing.before_twips, &value)
            }
            (NamespaceKind::Fo, b"margin-bottom") => {
                set_spacing_field(paragraph, |spacing| &mut spacing.after_twips, &value)
            }
            (NamespaceKind::Fo, b"line-height") => match value.strip_suffix('%') {
                Some(percent) => match percent.trim().parse::<u16>() {
                    Ok(percent) => {
                        paragraph
                            .spacing
                            .get_or_insert_with(Default::default)
                            .line_percent = Some(percent);
                        true
                    }
                    Err(_) => false,
                },
                None => false,
            },
            (NamespaceKind::Fo, b"keep-with-next") => {
                paragraph.keep_next = keep_flag(&value, "always");
                paragraph.keep_next.is_some()
            }
            (NamespaceKind::Fo, b"keep-together") => {
                paragraph.keep_lines = keep_flag(&value, "always");
                paragraph.keep_lines.is_some()
            }
            (NamespaceKind::Fo, b"break-before") => {
                paragraph.page_break_before = keep_flag(&value, "page");
                paragraph.page_break_before.is_some()
            }
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

fn read_table_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::Table) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.table-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Table, b"align") => match value.trim() {
                "left" | "start" => {
                    style.style.table_alignment = Some(Alignment::Start);
                    true
                }
                "center" => {
                    style.style.table_alignment = Some(Alignment::Center);
                    true
                }
                "right" | "end" => {
                    style.style.table_alignment = Some(Alignment::End);
                    true
                }
                _ => false,
            },
            (NamespaceKind::Style, b"width") => match parse_length_to_twips(&value) {
                Some(twips)
                    if (0..=31_680).contains(&twips) && style.style.table_width.is_none() =>
                {
                    style.style.table_width = Some(TableWidth {
                        value: twips,
                        width_type: WidthType::Dxa,
                    });
                    true
                }
                _ => false,
            },
            (NamespaceKind::Style, b"rel-width") => match value.trim().strip_suffix('%') {
                Some(percent) => match percent.trim().parse::<i32>() {
                    Ok(percent)
                        if (0..=100).contains(&percent) && style.style.table_width.is_none() =>
                    {
                        style.style.table_width = Some(TableWidth {
                            value: percent * 50,
                            width_type: WidthType::Pct,
                        });
                        true
                    }
                    _ => false,
                },
                None => false,
            },
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

fn read_table_row_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::TableRow) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.table-row-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = if namespace_kind(&namespace) == NamespaceKind::Style
            && matches!(local.as_ref(), b"row-height" | b"min-row-height")
        {
            match parse_length_to_twips(&value) {
                Some(twips) if (0..=31_680).contains(&twips) => {
                    let rule = if local.as_ref() == b"row-height" {
                        HeightRule::Exact
                    } else {
                        HeightRule::AtLeast
                    };
                    style.style.row_height = RowHeight {
                        value_twips: Some(u32::try_from(twips).unwrap_or(0)),
                        rule: Some(rule),
                    };
                    true
                }
                _ => false,
            }
        } else {
            false
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

fn read_table_cell_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::TableCell) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.table-cell-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Fo, b"background-color") => {
                if value.trim().eq_ignore_ascii_case("transparent") {
                    true
                } else {
                    match parse_rgb_color(&value) {
                        Some(color) => {
                            style.style.cell_shading_fill = Some(color);
                            true
                        }
                        None => false,
                    }
                }
            }
            (NamespaceKind::Style, b"vertical-align") => match value.trim() {
                "top" => {
                    style.style.cell_vertical_alignment = Some(CellVerticalAlignment::Top);
                    true
                }
                "middle" => {
                    style.style.cell_vertical_alignment = Some(CellVerticalAlignment::Center);
                    true
                }
                "bottom" => {
                    style.style.cell_vertical_alignment = Some(CellVerticalAlignment::Bottom);
                    true
                }
                "automatic" => true,
                _ => false,
            },
            (NamespaceKind::Fo, b"border") => match parse_fo_border(&value) {
                Some(edge) => {
                    let borders = &mut style.style.cell_borders;
                    borders.top = Some(edge.clone());
                    borders.start = Some(edge.clone());
                    borders.bottom = Some(edge.clone());
                    borders.end = Some(edge);
                    true
                }
                None => false,
            },
            (NamespaceKind::Fo, b"border-top") => set_cell_border(style, |b| &mut b.top, &value),
            (NamespaceKind::Fo, b"border-bottom") => {
                set_cell_border(style, |b| &mut b.bottom, &value)
            }
            (NamespaceKind::Fo, b"border-left") => set_cell_border(style, |b| &mut b.start, &value),
            (NamespaceKind::Fo, b"border-right") => set_cell_border(style, |b| &mut b.end, &value),
            (NamespaceKind::Fo, b"padding") => match parse_cell_padding(&value) {
                Some(twips) => {
                    let margins = &mut style.style.cell_margins;
                    margins.top_twips = Some(twips);
                    margins.start_twips = Some(twips);
                    margins.bottom_twips = Some(twips);
                    margins.end_twips = Some(twips);
                    true
                }
                None => false,
            },
            (NamespaceKind::Fo, b"padding-top") => {
                set_cell_padding(style, |m| &mut m.top_twips, &value)
            }
            (NamespaceKind::Fo, b"padding-bottom") => {
                set_cell_padding(style, |m| &mut m.bottom_twips, &value)
            }
            (NamespaceKind::Fo, b"padding-left") => {
                set_cell_padding(style, |m| &mut m.start_twips, &value)
            }
            (NamespaceKind::Fo, b"padding-right") => {
                set_cell_padding(style, |m| &mut m.end_twips, &value)
            }
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

fn read_draw_gradient(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    gradients: &mut Gradients,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let mut name: Option<String> = None;
    let mut style_kind: Option<OdfGradientKind> = None;
    let mut start_color: Option<RgbColor> = None;
    let mut end_color: Option<RgbColor> = None;
    let mut angle_tenths = 0_i32;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) != NamespaceKind::Draw {
            continue;
        }
        match local.as_ref() {
            b"name" => name = Some(value.trim().to_owned()),
            b"style" => {
                style_kind = Some(match value.trim() {
                    "linear" | "axial" => OdfGradientKind::Linear,
                    "radial" | "ellipsoid" | "square" | "rectangular" => OdfGradientKind::Radial,
                    _ => {
                        reporter
                            .report("odf.draw.gradient-style".to_owned(), ModelOutcome::Degraded);
                        OdfGradientKind::Radial
                    }
                });
            }
            b"start-color" => start_color = parse_rgb_color(value.trim()),
            b"end-color" => end_color = parse_rgb_color(value.trim()),
            b"angle" => angle_tenths = value.trim().parse::<i32>().unwrap_or(0),
            b"start-intensity" | b"end-intensity" => {
                if value.trim() != "100%" {
                    reporter.report(
                        "odf.draw.gradient-intensity".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
            }
            b"border" => {
                let border = value.trim();
                if border != "0%" && border != "0" {
                    reporter.report(
                        "odf.draw.gradient-border".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
            }
            _ => {}
        }
    }
    let (Some(name), Some(start_color), Some(end_color)) = (name, start_color, end_color) else {
        reporter.report(
            "odf.draw.gradient-incomplete".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    };
    let kind = style_kind.unwrap_or(OdfGradientKind::Linear);
    let gradient = OdfGradient {
        kind,
        start_color,
        end_color,
        angle_tenths: match kind {
            OdfGradientKind::Linear => angle_tenths,
            OdfGradientKind::Radial => 0,
        },
    };
    if gradients.insert(name, gradient).is_some() {
        reporter.report(
            "odf.draw.gradient-shadowed".to_owned(),
            ModelOutcome::Degraded,
        );
    }
    Ok(())
}

fn read_draw_stroke_dash(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    dashes: &mut DashDefs,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let mut name: Option<String> = None;
    let mut round = false;
    let mut dots1 = 0_u32;
    let mut dots1_len_emu = 0_i64;
    let mut dots2 = 0_u32;
    let mut dots2_len_emu = 0_i64;
    let mut distance_emu = 0_i64;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) != NamespaceKind::Draw {
            continue;
        }
        match local.as_ref() {
            b"name" => name = Some(value.trim().to_owned()),
            b"style" => round = value.trim() == "round",
            b"dots1" => dots1 = value.trim().parse::<u32>().unwrap_or(0),
            b"dots1-length" => dots1_len_emu = parse_emu(&value).unwrap_or(0),
            b"dots2" => dots2 = value.trim().parse::<u32>().unwrap_or(0),
            b"dots2-length" => dots2_len_emu = parse_emu(&value).unwrap_or(0),
            b"distance" => distance_emu = parse_emu(&value).unwrap_or(0),
            _ => {}
        }
    }
    let Some(name) = name else {
        reporter.report(
            "odf.draw.stroke-dash-incomplete".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    };
    let dash = OdfDashDef {
        round,
        dots1,
        dots1_len_emu,
        dots2,
        dots2_len_emu: if dots2 == 0 { 0 } else { dots2_len_emu },
        distance_emu,
    };
    if dashes.insert(name, dash).is_some() {
        reporter.report(
            "odf.draw.stroke-dash-shadowed".to_owned(),
            ModelOutcome::Degraded,
        );
    }
    Ok(())
}

fn read_graphic_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::Graphic) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.graphic-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Style, b"wrap") => {
                style.style.graphic_wrap = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Style, b"run-through") => {
                style.style.graphic_run_through = Some(value.trim().to_owned());
                true
            }
            (
                NamespaceKind::Fo,
                name @ (b"margin-top" | b"margin-bottom" | b"margin-left" | b"margin-right"),
            ) => {
                let parsed = parse_emu(&value);
                if parsed.is_none() {
                    reporter.report(
                        "odf.style.graphic-margin-dropped".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
                match name {
                    b"margin-top" => style.style.graphic_margin_top = parsed,
                    b"margin-bottom" => style.style.graphic_margin_bottom = parsed,
                    b"margin-left" => style.style.graphic_margin_left = parsed,
                    _ => style.style.graphic_margin_right = parsed,
                }
                true
            }
            (NamespaceKind::Draw, b"fill") => {
                style.style.graphic_fill = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Draw, b"fill-color") => {
                style.style.graphic_fill_color = parse_rgb_color(&value);
                style.style.graphic_fill_color.is_some()
            }
            (NamespaceKind::Draw, b"fill-gradient-name") => {
                style.style.graphic_fill_gradient_name = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Draw, b"stroke") => {
                style.style.graphic_stroke = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Draw, b"stroke-dash") => {
                style.style.graphic_stroke_dash_name = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Svg, b"stroke-color") => {
                style.style.graphic_stroke_color = parse_rgb_color(&value);
                style.style.graphic_stroke_color.is_some()
            }
            (NamespaceKind::Svg, b"stroke-width") => {
                style.style.graphic_stroke_width = parse_emu(&value);
                style.style.graphic_stroke_width.is_some()
            }
            (NamespaceKind::Style, b"horizontal-pos") => {
                style.style.graphic_horizontal_pos = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Style, b"vertical-pos") => {
                style.style.graphic_vertical_pos = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Style, b"horizontal-rel") => {
                style.style.graphic_horizontal_rel = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Style, b"vertical-rel") => {
                style.style.graphic_vertical_rel = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Draw, b"mirror") => {
                style.style.graphic_mirror = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Fo, b"clip") => {
                reporter.report(
                    "odf.style.graphic-clip-deferred".to_owned(),
                    ModelOutcome::Degraded,
                );
                true
            }
            (NamespaceKind::Fo, b"border") => {
                let trimmed = value.trim();
                if !(trimmed.is_empty() || trimmed == "none") {
                    match parse_graphic_border(trimmed) {
                        Some(border) => style.style.graphic_border = Some(border),
                        None => reporter.report(
                            "odf.style.graphic-border-dropped".to_owned(),
                            ModelOutcome::Degraded,
                        ),
                    }
                }
                true
            }
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

fn set_cell_border(
    style: &mut OpenStyle,
    edge: impl FnOnce(&mut TableBorders) -> &mut Option<BorderEdge>,
    value: &str,
) -> bool {
    match parse_fo_border(value) {
        Some(border) => {
            *edge(&mut style.style.cell_borders) = Some(border);
            true
        }
        None => false,
    }
}

fn parse_cell_padding(value: &str) -> Option<i32> {
    let twips = parse_length_to_twips(value)?;
    (0..=31_680).contains(&twips).then_some(twips)
}

fn set_cell_padding(
    style: &mut OpenStyle,
    edge: impl FnOnce(&mut CellMargins) -> &mut Option<i32>,
    value: &str,
) -> bool {
    match parse_cell_padding(value) {
        Some(twips) => {
            *edge(&mut style.style.cell_margins) = Some(twips);
            true
        }
        None => false,
    }
}

fn parse_fo_border(value: &str) -> Option<BorderEdge> {
    let mut width = None;
    let mut color = None;
    let mut style = None;
    for token in value.split_whitespace() {
        if token.starts_with('#') {
            let rgb = parse_rgb_color(token)?;
            if color.is_some() {
                return None;
            }
            color = Some(rgb);
        } else if token.ends_with("pt")
            || token.ends_with("cm")
            || token.ends_with("mm")
            || token.ends_with("in")
        {
            if width.is_some() {
                return None;
            }
            width = Some(parse_border_width_eighths(token)?);
        } else if matches!(token, "thin" | "medium" | "thick") {
            if width.is_some() {
                return None;
            }
            width = Some(match token {
                "thin" => 4,
                "medium" => 8,
                _ => 12,
            });
        } else {
            if style.is_some() {
                return None;
            }
            if token.is_empty() || token.len() > 32 {
                return None;
            }
            style = Some(token.to_owned());
        }
    }
    Some(BorderEdge {
        style: style?,
        size_eighth_points: width,
        color,
        space_points: None,
        theme_color: None,
    })
}

fn parse_graphic_border(value: &str) -> Option<(RgbColor, i64)> {
    let mut width: Option<i64> = None;
    let mut color: Option<RgbColor> = None;
    let mut solid = false;
    let mut had_style = false;
    for token in value.split_whitespace() {
        if token.starts_with('#') {
            if color.is_some() {
                return None;
            }
            color = Some(parse_rgb_color(token)?);
        } else if token.ends_with("cm")
            || token.ends_with("mm")
            || token.ends_with("in")
            || token.ends_with("pt")
            || token.ends_with("pc")
        {
            if width.is_some() {
                return None;
            }
            width = Some(parse_emu(token)?);
        } else {
            if had_style {
                return None;
            }
            had_style = true;
            solid = token == "solid";
        }
    }
    if !solid {
        return None;
    }
    Some((color?, width.unwrap_or(0)))
}

fn parse_border_width_eighths(token: &str) -> Option<u32> {
    let eighths = if let Some(pt) = token.strip_suffix("pt") {
        let thousandths = parse_decimal_thousandths(pt.trim())?;
        u32::try_from(thousandths.checked_mul(8)?.checked_add(500)? / 1000).ok()?
    } else {
        let (number, pt_per_unit) = if let Some(cm) = token.strip_suffix("cm") {
            (cm, 72.0 / 2.54)
        } else if let Some(mm) = token.strip_suffix("mm") {
            (mm, 72.0 / 25.4)
        } else if let Some(inch) = token.strip_suffix("in") {
            (inch, 72.0)
        } else {
            return None;
        };
        let pt: f64 = number.trim().parse().ok()?;
        let eighths = (pt * pt_per_unit * 8.0).round();
        if !eighths.is_finite() || eighths < 0.0 || eighths > f64::from(u32::MAX) {
            return None;
        }
        eighths as u32
    };
    (eighths <= 1024).then_some(eighths)
}

fn parse_decimal_thousandths(value: &str) -> Option<i64> {
    let (whole, frac) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    if frac.len() > 3
        || !frac.bytes().all(|byte| byte.is_ascii_digit())
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let thousandths: i64 = format!("{frac:0<3}").parse().ok()?;
    whole.checked_mul(1000)?.checked_add(thousandths)
}

fn read_table_column_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::TableColumn) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.table-column-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = if namespace_kind(&namespace) == NamespaceKind::Style
            && local.as_ref() == b"column-width"
        {
            match parse_length_to_twips(&value) {
                Some(twips) if (0..=MAX_COLUMN_WIDTH_TWIPS).contains(&twips) => {
                    style.style.column_width_twips = Some(twips);
                    true
                }
                _ => false,
            }
        } else {
            false
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

fn set_indent_field(
    paragraph: &mut ParagraphProperties,
    field: impl FnOnce(&mut Indentation) -> &mut Option<i32>,
    value: &str,
) -> bool {
    match parse_length_to_twips(value) {
        Some(twips) => {
            *field(paragraph.indentation.get_or_insert_with(Default::default)) = Some(twips);
            true
        }
        None => false,
    }
}

fn set_spacing_field(
    paragraph: &mut ParagraphProperties,
    field: impl FnOnce(&mut Spacing) -> &mut Option<i32>,
    value: &str,
) -> bool {
    match parse_length_to_twips(value) {
        Some(twips) => {
            *field(paragraph.spacing.get_or_insert_with(Default::default)) = Some(twips);
            true
        }
        None => false,
    }
}

fn parse_length_to_twips(value: &str) -> Option<i32> {
    let value = value.trim();
    if let Some(pt) = value.strip_suffix("pt") {
        return parse_pt_to_twips(pt.trim());
    }
    let (number, twips_per_unit) = if let Some(cm) = value.strip_suffix("cm") {
        (cm, 1440.0 / 2.54)
    } else if let Some(mm) = value.strip_suffix("mm") {
        (mm, 1440.0 / 25.4)
    } else if let Some(inch) = value.strip_suffix("in") {
        (inch, 1440.0)
    } else {
        return None;
    };
    let parsed: f64 = number.trim().parse().ok()?;
    let twips = (parsed * twips_per_unit).round();
    if twips.is_finite() && twips.abs() < f64::from(i32::MAX) {
        Some(twips as i32)
    } else {
        None
    }
}

fn parse_pt_to_twips(number: &str) -> Option<i32> {
    let (negative, number) = match number.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, number),
    };
    let (whole, frac) = number.split_once('.').unwrap_or((number, ""));
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    if frac.len() > 2 || !frac.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else if whole.bytes().all(|byte| byte.is_ascii_digit()) {
        whole.parse().ok()?
    } else {
        return None;
    };
    let hundredths: i64 = format!("{frac:0<2}").parse().ok()?;
    let total_hundredths = whole.checked_mul(100)?.checked_add(hundredths)?;
    if total_hundredths % 5 != 0 {
        return None;
    }
    let twips = total_hundredths / 5;
    let twips = i32::try_from(if negative { -twips } else { twips }).ok()?;
    (twips != i32::MIN).then_some(twips)
}

fn parse_toggle(value: &str, enabled: &str, disabled: &str) -> Option<bool> {
    match value {
        value if value == enabled => Some(true),
        value if value == disabled => Some(false),
        _ => None,
    }
}

fn parse_text_position(value: &str) -> Option<VerticalAlignment> {
    let first = value.split_whitespace().next()?;
    if first == "super" {
        return Some(VerticalAlignment::Superscript);
    }
    if first == "sub" {
        return Some(VerticalAlignment::Subscript);
    }
    let percent: i32 = first.strip_suffix('%')?.parse().ok()?;
    if percent > 0 {
        Some(VerticalAlignment::Superscript)
    } else if percent < 0 {
        Some(VerticalAlignment::Subscript)
    } else {
        None
    }
}

fn parse_rgb_color(value: &str) -> Option<RgbColor> {
    let value = value.strip_prefix('#')?;
    if value.len() != 6 || !value.is_ascii() {
        return None;
    }
    Some(RgbColor {
        r: u8::from_str_radix(&value[0..2], 16).ok()?,
        g: u8::from_str_radix(&value[2..4], 16).ok()?,
        b: u8::from_str_radix(&value[4..6], 16).ok()?,
    })
}

fn parse_half_points(value: &str) -> Option<u32> {
    let value = value.strip_suffix("pt")?;
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let whole = whole.parse::<u32>().ok()?;
    let scale = 10_u32.checked_pow(u32::try_from(fraction.len()).ok()?)?;
    let fraction = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u32>().ok()?
    };
    let doubled_fraction = fraction.checked_mul(2)?;
    if doubled_fraction % scale != 0 {
        return None;
    }
    let result = whole
        .checked_mul(2)?
        .checked_add(doubled_fraction / scale)?;
    (1..=65_534).contains(&result).then_some(result)
}

pub fn import_content_xml(
    bytes: &[u8],
    expected_version: OdfVersion,
    limits: OdfImportLimits,
) -> Result<OdtImport, OdfError> {
    import_content_xml_with_cancellation(
        bytes,
        expected_version,
        limits,
        &CancellationToken::default(),
    )
}

pub fn import_content_xml_with_cancellation(
    bytes: &[u8],
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
) -> Result<OdtImport, OdfError> {
    import_content_xml_with_styles_and_cancellation(
        bytes,
        None,
        expected_version,
        limits,
        cancellation,
    )
}

pub(crate) fn import_content_xml_with_styles_and_cancellation(
    bytes: &[u8],
    styles_bytes: Option<&[u8]>,
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
) -> Result<OdtImport, OdfError> {
    import_text_flow(
        bytes,
        styles_bytes,
        expected_version,
        limits,
        cancellation,
        None,
    )
}

pub(crate) fn import_region_flow(
    bytes: &[u8],
    styles_bytes: &[u8],
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
    salt: &[u8],
) -> Result<OdtImport, OdfError> {
    import_text_flow(
        bytes,
        Some(styles_bytes),
        expected_version,
        limits,
        cancellation,
        Some(salt),
    )
}

fn import_text_flow(
    bytes: &[u8],
    styles_bytes: Option<&[u8]>,
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
    salt: Option<&[u8]>,
) -> Result<OdtImport, OdfError> {
    limits.validate()?;
    enforce("odf_content_bytes", bytes.len(), limits.max_content_bytes)?;
    if let Some(styles_bytes) = styles_bytes {
        enforce(
            "odf_styles_bytes",
            styles_bytes.len(),
            limits.max_styles_bytes,
        )?;
    }
    check_cancelled(cancellation)?;

    let mut reporter = Reporter::new(limits.max_report_features);
    let style_catalog = parse_style_catalog(
        bytes,
        styles_bytes,
        expected_version,
        limits,
        cancellation,
        &mut reporter,
    )?;
    let draw_defs = DrawDefs {
        gradients: &style_catalog.gradients,
        dashes: &style_catalog.dashes,
    };

    let mut reader = NsReader::from_reader(bytes);
    reader
        .resolver_mut()
        .set_max_declarations_per_element(MAX_NAMESPACE_DECLARATIONS_PER_ELEMENT);
    let mut buffer = Vec::new();
    let mut depth = 0_usize;
    let mut elements = 0_usize;
    let mut attributes = 0_usize;
    let mut attribute_bytes = 0_usize;
    let mut text_bytes = 0_usize;
    let mut inline_nodes = 0_usize;
    let mut root_seen = false;
    let mut root_closed = false;
    let mut body_seen = false;
    let mut body_depth = None;
    let mut text_body_depth = None;
    let mut automatic_styles_depth = None;
    let mut leaf_depth = None;
    let mut body_kind_seen = false;
    let mut current = None;
    let mut active_link = None;
    let mut paragraphs = Vec::new();
    let mut blocks = Vec::new();
    let mut open_tables = Vec::new();
    let mut bookmarks = Vec::new();
    let mut open_bookmarks = BTreeMap::new();
    let mut active_run_properties = RunProperties::default();
    let mut open_spans = Vec::new();
    let mut open_lists = Vec::new();
    let mut open_list_items = Vec::new();
    let mut list_count = 0_usize;
    let mut list_instances = 0_usize;
    let mut list_overrides: BTreeMap<(usize, u8), u16> = BTreeMap::new();
    let mut drawings: Vec<DrawingDraft> = Vec::new();
    let mut anchored_drawings: Vec<AnchoredDrawingDraft> = Vec::new();
    let mut shapes: Vec<ShapeDraft> = Vec::new();
    let mut groups: Vec<GroupDraft> = Vec::new();
    let mut comments: Vec<CommentDraft> = Vec::new();
    let mut table_count = 0_usize;
    let mut table_row_count = 0_usize;
    let mut table_cell_count = 0_usize;
    let mut notes = Vec::new();
    let mut note_source_ids = BTreeSet::new();
    let mut open_note = None;
    let mut open_toc: Option<OpenToc> = None;
    let mut revision_meta: BTreeMap<String, RevisionMeta> = BTreeMap::new();
    let mut open_revision: Option<OpenRevision> = None;
    let mut form_controls: BTreeMap<String, FormControlDraft> = BTreeMap::new();

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                if leaf_depth.is_some() {
                    return Err(OdfError::MalformedContent);
                }
                depth = depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_xml_depth", depth, limits.max_xml_depth)?;
                elements = checked_increment(elements)?;
                enforce(
                    "odf_content_xml_elements",
                    elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(&reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                    skip_active_subtree(
                        &mut reader,
                        limits,
                        depth,
                        &mut elements,
                        &mut attributes,
                        &mut attribute_bytes,
                        cancellation,
                    )?;
                    depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    buffer.clear();
                    continue;
                }
                if !root_seen {
                    if depth != 1 || !is_name(&name, NamespaceKind::Office, b"document-content") {
                        return Err(OdfError::MalformedContent);
                    }
                    root_seen = true;
                    let version = read_version(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                        &mut reporter,
                    )?;
                    if version != expected_version {
                        return Err(OdfError::ManifestMismatch);
                    }
                } else if depth == 2 && is_name(&name, NamespaceKind::Office, b"automatic-styles") {
                    automatic_styles_depth = Some(depth);
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if automatic_styles_depth.is_some() {
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else {
                    if root_closed {
                        return Err(OdfError::MalformedContent);
                    }
                    if text_body_depth.is_some()
                        && current.is_some()
                        && is_name(&name, NamespaceKind::Text, b"note")
                    {
                        start_note(
                            &reader,
                            &element,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut current,
                            &mut active_link,
                            &mut active_run_properties,
                            &mut open_spans,
                            &mut open_lists,
                            &mut open_list_items,
                            &mut open_bookmarks,
                            &open_tables,
                            &notes,
                            &mut note_source_ids,
                            &mut open_note,
                            &mut reporter,
                        )?;
                    } else if open_note
                        .as_ref()
                        .is_some_and(|note: &OpenNote| note.body_depth.is_none())
                    {
                        if !process_note_container_start(
                            &reader,
                            &element,
                            &name,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut open_note,
                            false,
                            &mut reporter,
                        )? {
                            return Err(OdfError::MalformedContent);
                        }
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && is_name(&name, NamespaceKind::Text, b"list")
                    {
                        start_list(
                            &reader,
                            &element,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut open_lists,
                            &open_list_items,
                            &mut list_count,
                            &mut list_instances,
                            &style_catalog.lists,
                            &mut reporter,
                        )?;
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && is_name(&name, NamespaceKind::Text, b"list-item")
                    {
                        start_list_item(
                            &reader,
                            &element,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &open_lists,
                            &mut open_list_items,
                            &mut list_overrides,
                            &mut reporter,
                        )?;
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && name.namespace == NamespaceKind::Table
                    {
                        process_table_start(
                            &reader,
                            &element,
                            &name,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut open_tables,
                            &mut table_count,
                            &mut leaf_depth,
                            &style_catalog.automatic,
                            &mut reporter,
                        )?;
                    } else if text_body_depth.is_some()
                        && current.is_some()
                        && is_name(&name, NamespaceKind::Draw, b"g")
                    {
                        if let Some(group) = parse_draw_group(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut text_bytes,
                            &style_catalog.automatic,
                            draw_defs,
                            cancellation,
                            &mut reporter,
                        )? {
                            let index = groups.len();
                            groups.push(group);
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            push_inline_draft(
                                current.as_mut().ok_or(OdfError::MalformedContent)?,
                                &mut active_link,
                                InlineDraft::Group(index),
                            );
                        }
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_some()
                        && is_name(&name, NamespaceKind::Draw, b"frame")
                    {
                        if let Some(content) = parse_draw_frame(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut text_bytes,
                            &style_catalog.automatic,
                            cancellation,
                            &mut reporter,
                        )? {
                            let draft = match content {
                                FrameContent::Image(image) => {
                                    let index = drawings.len();
                                    drawings.push(image);
                                    InlineDraft::Drawing(index)
                                }
                                FrameContent::TextBox(text_box) => {
                                    let extent = match (text_box.width_emu, text_box.height_emu) {
                                        (Some(width), Some(height)) => Some((width, height)),
                                        _ => None,
                                    };
                                    InlineDraft::TextBox {
                                        body: text_box.body,
                                        extent,
                                    }
                                }
                                FrameContent::AnchoredImage(anchored) => {
                                    let index = anchored_drawings.len();
                                    anchored_drawings.push(anchored);
                                    InlineDraft::AnchoredDrawing(index)
                                }
                            };
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            push_inline_draft(
                                current.as_mut().ok_or(OdfError::MalformedContent)?,
                                &mut active_link,
                                draft,
                            );
                        }
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if let Some(geometry) = text_body_depth
                        .is_some()
                        .then(|| {
                            current
                                .is_some()
                                .then(|| draw_shape_geometry(&name))
                                .flatten()
                        })
                        .flatten()
                    {
                        if let Some(shape) = parse_draw_shape(
                            &mut reader,
                            &element,
                            geometry,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &style_catalog.automatic,
                            draw_defs,
                            cancellation,
                            &mut reporter,
                        )? {
                            let index = shapes.len();
                            shapes.push(shape);
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            push_inline_draft(
                                current.as_mut().ok_or(OdfError::MalformedContent)?,
                                &mut active_link,
                                InlineDraft::Shape(index),
                            );
                        }
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_some()
                        && is_name(&name, NamespaceKind::Draw, b"line")
                    {
                        if let Some(shape) = parse_draw_line(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &style_catalog.automatic,
                            draw_defs,
                            cancellation,
                            &mut reporter,
                        )? {
                            let index = shapes.len();
                            shapes.push(shape);
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            push_inline_draft(
                                current.as_mut().ok_or(OdfError::MalformedContent)?,
                                &mut active_link,
                                InlineDraft::Shape(index),
                            );
                        }
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_some()
                        && is_name(&name, NamespaceKind::Office, b"annotation")
                    {
                        let draft = parse_annotation(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut text_bytes,
                            cancellation,
                            &mut reporter,
                        )?;
                        let index = comments.len();
                        comments.push(draft);
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        push_inline_draft(
                            current.as_mut().ok_or(OdfError::MalformedContent)?,
                            &mut active_link,
                            InlineDraft::CommentReference(index),
                        );
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_some()
                        && active_link.is_none()
                        && is_field_name(&name)
                    {
                        count_attributes_only(
                            &element,
                            &mut attributes,
                            &mut attribute_bytes,
                            limits,
                        )?;
                        if let Some(kind) = read_field_kind(&reader, &element, &name)? {
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            push_inline_draft(
                                current.as_mut().ok_or(OdfError::MalformedContent)?,
                                &mut active_link,
                                InlineDraft::Field(kind),
                            );
                        } else {
                            reporter.report(feature("element", &name), ModelOutcome::Degraded);
                        }
                        skip_active_subtree(
                            &mut reader,
                            limits,
                            depth,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            cancellation,
                        )?;
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && open_tables.is_empty()
                        && open_note.is_none()
                        && open_toc.is_none()
                        && is_name(&name, NamespaceKind::Text, b"tracked-changes")
                    {
                        revision_meta = parse_tracked_changes(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut text_bytes,
                            cancellation,
                            &mut reporter,
                        )?;
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && open_tables.is_empty()
                        && open_note.is_none()
                        && open_toc.is_none()
                        && is_name(&name, NamespaceKind::Office, b"forms")
                    {
                        form_controls = parse_forms(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            cancellation,
                            &mut reporter,
                        )?;
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && open_tables.is_empty()
                        && open_note.is_none()
                        && open_toc.is_none()
                        && is_name(&name, NamespaceKind::Text, b"table-of-content")
                    {
                        let toc_name = read_toc_name(
                            &reader,
                            &element,
                            &mut attributes,
                            &mut attribute_bytes,
                            limits,
                            &mut reporter,
                        )?;
                        open_toc = Some(OpenToc {
                            depth,
                            name: toc_name,
                            start_index: blocks.len(),
                        });
                    } else if open_toc.is_some()
                        && is_name(&name, NamespaceKind::Text, b"table-of-content-source")
                    {
                        reporter.report("odf.toc.source".to_owned(), ModelOutcome::Degraded);
                        count_attributes_only(
                            &element,
                            &mut attributes,
                            &mut attribute_bytes,
                            limits,
                        )?;
                        skip_active_subtree(
                            &mut reader,
                            limits,
                            depth,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            cancellation,
                        )?;
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if open_toc.is_some()
                        && is_name(&name, NamespaceKind::Text, b"index-body")
                    {
                        count_attributes_only(
                            &element,
                            &mut attributes,
                            &mut attribute_bytes,
                            limits,
                        )?;
                    } else {
                        process_start(
                            &reader,
                            &element,
                            &name,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut body_seen,
                            &mut body_depth,
                            &mut text_body_depth,
                            &mut leaf_depth,
                            &mut body_kind_seen,
                            &mut current,
                            &mut active_link,
                            &mut bookmarks,
                            &mut open_bookmarks,
                            &mut inline_nodes,
                            &mut text_bytes,
                            &style_catalog.automatic,
                            &open_lists,
                            &mut open_list_items,
                            &mut active_run_properties,
                            &mut open_spans,
                            &mut reporter,
                        )?;
                    }
                }
            }
            Event::Empty(element) => {
                elements = checked_increment(elements)?;
                enforce(
                    "odf_content_xml_elements",
                    elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                if !root_seen || root_closed {
                    return Err(OdfError::MalformedContent);
                }
                let name = resolved_name(&reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                    buffer.clear();
                    continue;
                }
                if (depth + 1 == 2 && is_name(&name, NamespaceKind::Office, b"automatic-styles"))
                    || automatic_styles_depth.is_some()
                {
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && active_link.is_none()
                    && is_field_name(&name)
                {
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                    if let Some(kind) = read_field_kind(&reader, &element, &name)? {
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        push_inline_draft(
                            current.as_mut().ok_or(OdfError::MalformedContent)?,
                            &mut active_link,
                            InlineDraft::Field(kind),
                        );
                    } else {
                        reporter.report(feature("element", &name), ModelOutcome::Degraded);
                    }
                } else if let Some(geometry) = text_body_depth
                    .is_some()
                    .then(|| {
                        current
                            .is_some()
                            .then(|| draw_shape_geometry(&name))
                            .flatten()
                    })
                    .flatten()
                {
                    if let Some(shape) = build_shape_draft(
                        &reader,
                        &element,
                        geometry,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &style_catalog.automatic,
                        draw_defs,
                        &mut reporter,
                    )? {
                        let index = shapes.len();
                        shapes.push(shape);
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        push_inline_draft(
                            current.as_mut().ok_or(OdfError::MalformedContent)?,
                            &mut active_link,
                            InlineDraft::Shape(index),
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Draw, b"line")
                {
                    if let Some(shape) = build_line_draft(
                        &reader,
                        &element,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &style_catalog.automatic,
                        draw_defs,
                        &mut reporter,
                    )? {
                        let index = shapes.len();
                        shapes.push(shape);
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        push_inline_draft(
                            current.as_mut().ok_or(OdfError::MalformedContent)?,
                            &mut active_link,
                            InlineDraft::Shape(index),
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Text, b"change-start")
                {
                    let change_id = read_change_id(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                    )?;
                    let meta = change_id
                        .as_ref()
                        .and_then(|id| revision_meta.get(id))
                        .filter(|meta| meta.kind == RevisionKind::Insertion)
                        .cloned();
                    if let (Some(change_id), Some(meta)) = (change_id, meta)
                        && active_link.is_none()
                        && open_revision.is_none()
                    {
                        let paragraph = current.as_mut().ok_or(OdfError::MalformedContent)?;
                        paragraph.merge_barrier = true;
                        open_revision = Some(OpenRevision {
                            change_id,
                            meta,
                            start_index: paragraph.inlines.len(),
                        });
                    } else {
                        reporter.report(
                            "odf.tracked-change.unsupported".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Text, b"change-end")
                {
                    let change_id = read_change_id(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                    )?;
                    let matches = open_revision
                        .as_ref()
                        .is_some_and(|open| change_id.as_deref() == Some(open.change_id.as_str()));
                    if matches && active_link.is_none() {
                        let open = open_revision.take().ok_or(OdfError::MalformedContent)?;
                        let paragraph = current.as_mut().ok_or(OdfError::MalformedContent)?;
                        let captured = if open.start_index <= paragraph.inlines.len() {
                            paragraph.inlines.split_off(open.start_index)
                        } else {
                            Vec::new()
                        };
                        if captured.is_empty() {
                            reporter.report(
                                "odf.tracked-change.empty".to_owned(),
                                ModelOutcome::Omitted,
                            );
                        } else {
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            let revision_id =
                                Some(open.change_id).filter(|id| id.len() <= 64 && !id.is_empty());
                            paragraph.inlines.push(InlineDraft::Revision {
                                kind: open.meta.kind,
                                author: open.meta.author,
                                date: open.meta.date,
                                revision_id,
                                inlines: captured,
                            });
                        }
                    } else {
                        reporter.report(
                            "odf.tracked-change.unmatched".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Text, b"change")
                {
                    let change_id = read_change_id(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                    )?;
                    let meta = change_id
                        .as_ref()
                        .and_then(|id| revision_meta.get(id))
                        .filter(|meta| meta.kind == RevisionKind::Deletion)
                        .cloned();
                    if let (Some(change_id), Some(meta)) = (change_id, meta)
                        && let Some(deleted) = meta.deleted
                        && active_link.is_none()
                    {
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        let revision_id =
                            Some(change_id).filter(|id| id.len() <= 64 && !id.is_empty());
                        current
                            .as_mut()
                            .ok_or(OdfError::MalformedContent)?
                            .inlines
                            .push(InlineDraft::Revision {
                                kind: RevisionKind::Deletion,
                                author: meta.author,
                                date: meta.date,
                                revision_id,
                                inlines: vec![InlineDraft::Text {
                                    text: deleted,
                                    properties: Box::new(RunProperties::default()),
                                    style_ref: None,
                                }],
                            });
                    } else {
                        reporter.report(
                            "odf.tracked-change.deletion".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Draw, b"control")
                {
                    let control_id = read_draw_control_id(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                    )?;
                    let control = control_id
                        .as_ref()
                        .and_then(|id| form_controls.get(id).cloned());
                    if let Some(control) = control
                        && active_link.is_none()
                    {
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        push_inline_draft(
                            current.as_mut().ok_or(OdfError::MalformedContent)?,
                            &mut active_link,
                            InlineDraft::FormField(control),
                        );
                    } else {
                        reporter.report(
                            "odf.form.control-unresolved".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Text, b"note")
                {
                    return Err(OdfError::MalformedContent);
                } else if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.body_depth.is_none())
                {
                    if !process_note_container_start(
                        &reader,
                        &element,
                        &name,
                        depth + 1,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &mut open_note,
                        true,
                        &mut reporter,
                    )? {
                        return Err(OdfError::MalformedContent);
                    }
                } else if text_body_depth.is_some()
                    && current.is_none()
                    && name.namespace == NamespaceKind::Table
                {
                    process_table_empty(
                        &reader,
                        &element,
                        &name,
                        depth + 1,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &mut open_tables,
                        &mut table_row_count,
                        &mut table_cell_count,
                        &style_catalog.automatic,
                        &mut reporter,
                    )?;
                } else {
                    process_empty(
                        &reader,
                        &element,
                        &name,
                        depth + 1,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &mut body_seen,
                        body_depth,
                        text_body_depth,
                        &mut body_kind_seen,
                        &mut current,
                        &mut active_link,
                        &mut bookmarks,
                        &mut open_bookmarks,
                        &mut paragraphs,
                        &mut blocks,
                        &mut open_tables,
                        &mut open_note,
                        &mut inline_nodes,
                        &mut text_bytes,
                        &style_catalog.automatic,
                        &open_lists,
                        &mut open_list_items,
                        &mut active_run_properties,
                        &mut open_spans,
                        &mut reporter,
                    )?;
                }
            }
            Event::End(element) => {
                if leaf_depth == Some(depth) {
                    leaf_depth = None;
                }
                if active_link
                    .as_ref()
                    .is_some_and(|link: &LinkDraft| link.depth == depth)
                {
                    finish_link(&mut current, &mut active_link, &mut reporter)?;
                }
                if open_spans
                    .last()
                    .is_some_and(|span: &OpenSpan| span.depth == depth)
                {
                    let span = open_spans.pop().ok_or(OdfError::MalformedContent)?;
                    active_run_properties = span.previous_properties;
                    if let Some(paragraph) = current.as_mut() {
                        paragraph.style_ref = span.previous_style_ref;
                    }
                }
                if current
                    .as_ref()
                    .is_some_and(|paragraph: &ParagraphDraft| paragraph.depth == depth)
                {
                    if open_revision.take().is_some() {
                        reporter.report(
                            "odf.tracked-change.block-spanning".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                    let paragraph = current.take().ok_or(OdfError::MalformedContent)?;
                    push_paragraph_block(
                        &mut paragraphs,
                        &mut blocks,
                        &mut open_tables,
                        &mut open_note,
                        paragraph,
                        limits,
                    )?;
                    active_run_properties = RunProperties::default();
                }
                if open_list_items
                    .last()
                    .is_some_and(|item: &OpenListItem| item.depth == depth)
                {
                    open_list_items.pop();
                }
                if open_lists
                    .last()
                    .is_some_and(|list: &OpenList| list.depth == depth)
                {
                    open_lists.pop();
                }
                if open_tables.last().is_some_and(|table| {
                    table
                        .current_row
                        .as_ref()
                        .and_then(|row| row.current_cell.as_ref())
                        .is_some_and(|cell| cell.depth == depth)
                }) {
                    finish_table_cell(&mut open_tables, limits)?;
                }
                if open_tables.last().is_some_and(|table| {
                    table
                        .current_row
                        .as_ref()
                        .is_some_and(|row| row.depth == depth)
                }) {
                    finish_table_row(
                        &mut open_tables,
                        limits,
                        &mut table_row_count,
                        &mut table_cell_count,
                    )?;
                }
                if open_tables
                    .last()
                    .is_some_and(|table| table.row_container_depth == Some(depth))
                {
                    let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
                    table.row_container_depth = None;
                    table.row_container_header = false;
                }
                if open_tables.last().is_some_and(|table| table.depth == depth) {
                    finish_table(&mut open_tables, &mut blocks, &mut open_note)?;
                }
                if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.citation_depth == Some(depth))
                {
                    open_note
                        .as_mut()
                        .ok_or(OdfError::MalformedContent)?
                        .citation_depth = None;
                }
                if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.body_depth == Some(depth))
                {
                    open_note
                        .as_mut()
                        .ok_or(OdfError::MalformedContent)?
                        .body_depth = None;
                }
                if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.depth == depth)
                {
                    finish_note(
                        limits,
                        &mut current,
                        &mut active_link,
                        &mut active_run_properties,
                        &mut open_spans,
                        &mut open_lists,
                        &mut open_list_items,
                        &mut open_bookmarks,
                        &open_tables,
                        &mut inline_nodes,
                        &mut notes,
                        &mut open_note,
                        &mut reporter,
                    )?;
                }
                if open_toc
                    .as_ref()
                    .is_some_and(|toc: &OpenToc| toc.depth == depth)
                {
                    let toc = open_toc.take().ok_or(OdfError::MalformedContent)?;
                    let captured = blocks.split_off(toc.start_index);
                    if captured.is_empty() {
                        reporter.report("odf.toc.empty".to_owned(), ModelOutcome::Omitted);
                    } else {
                        blocks.push(BlockDraft::Toc(TocDraft {
                            name: toc.name,
                            blocks: captured,
                        }));
                    }
                }
                if automatic_styles_depth == Some(depth) {
                    automatic_styles_depth = None;
                }
                if text_body_depth == Some(depth) {
                    text_body_depth = None;
                }
                if body_depth == Some(depth) {
                    body_depth = None;
                }
                if depth == 1 {
                    if element.local_name().as_ref() != b"document-content" {
                        return Err(OdfError::MalformedContent);
                    }
                    root_closed = true;
                }
                depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
            }
            Event::Text(text) => {
                if leaf_depth.is_some() {
                    return Err(OdfError::MalformedContent);
                }
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                if let Some(note) = &mut open_note
                    && note.citation_depth.is_some()
                {
                    note.citation_has_text |= !value.is_empty();
                } else if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.body_depth.is_none())
                {
                    if !value.trim().is_empty() {
                        return Err(OdfError::MalformedContent);
                    }
                } else if let Some(paragraph) = &mut current {
                    append_text(
                        paragraph,
                        &mut active_link,
                        &value,
                        &active_run_properties,
                        &mut text_bytes,
                        limits,
                    )?;
                } else if !value.trim().is_empty() {
                    reporter.report(
                        "odf.text.outside-paragraph".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
            }
            Event::CData(text) => {
                if leaf_depth.is_some() {
                    return Err(OdfError::MalformedContent);
                }
                let value = text.decode().map_err(|_| OdfError::MalformedContent)?;
                if let Some(note) = &mut open_note
                    && note.citation_depth.is_some()
                {
                    note.citation_has_text |= !value.is_empty();
                } else if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.body_depth.is_none())
                {
                    if !value.trim().is_empty() {
                        return Err(OdfError::MalformedContent);
                    }
                } else if let Some(paragraph) = &mut current {
                    append_text(
                        paragraph,
                        &mut active_link,
                        &value,
                        &active_run_properties,
                        &mut text_bytes,
                        limits,
                    )?;
                } else if !value.trim().is_empty() {
                    reporter.report(
                        "odf.text.outside-paragraph".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
            }
            Event::GeneralRef(reference) => {
                if leaf_depth.is_some() {
                    return Err(OdfError::MalformedContent);
                }
                let value = decode_reference(&reference)?;
                if let Some(note) = &mut open_note
                    && note.citation_depth.is_some()
                {
                    note.citation_has_text |= !value.is_empty();
                } else if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.body_depth.is_none())
                {
                    if !value.trim().is_empty() {
                        return Err(OdfError::MalformedContent);
                    }
                } else if let Some(paragraph) = &mut current {
                    append_text(
                        paragraph,
                        &mut active_link,
                        &value,
                        &active_run_properties,
                        &mut text_bytes,
                        limits,
                    )?;
                } else if !value.trim().is_empty() {
                    reporter.report(
                        "odf.text.outside-paragraph".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
            }
            _ => {}
        }
        buffer.clear();
    }

    if !root_seen
        || !root_closed
        || depth != 0
        || body_depth.is_some()
        || text_body_depth.is_some()
        || automatic_styles_depth.is_some()
        || leaf_depth.is_some()
        || current.is_some()
        || active_link.is_some()
        || !open_spans.is_empty()
        || !open_lists.is_empty()
        || !open_list_items.is_empty()
        || !open_tables.is_empty()
        || open_note.is_some()
        || open_toc.is_some()
    {
        return Err(OdfError::MalformedContent);
    }
    if !body_kind_seen {
        return Err(OdfError::UnsupportedDocumentKind);
    }
    if blocks.is_empty() {
        push_paragraph_block(
            &mut paragraphs,
            &mut blocks,
            &mut open_tables,
            &mut open_note,
            ParagraphDraft {
                depth: 0,
                outline_level: None,
                alignment: None,
                paragraph_properties: ParagraphProperties::default(),
                numbering: None,
                inlines: Vec::new(),
                merge_barrier: false,
                style_ref: None,
                paragraph_style_ref: None,
            },
            limits,
        )?;
    }
    for index in open_bookmarks.into_values() {
        if let Some(bookmark) = bookmarks.get_mut(index) {
            bookmark.paired = false;
        }
        reporter.report(
            "odf.element.text.bookmark-start".to_owned(),
            ModelOutcome::Omitted,
        );
    }
    for paragraph in &mut paragraphs {
        normalize_inline_drafts(&mut paragraph.inlines, &bookmarks, &mut reporter);
    }
    enforce_expanded_block_limits(&blocks, &notes, &paragraphs, limits)?;
    let named_styles: BTreeMap<String, RunProperties> = style_catalog
        .automatic
        .iter()
        .filter(|((family, _), style)| *family == StyleFamily::Text && style.named)
        .map(|((_, name), style)| (name.clone(), style.run_properties.clone()))
        .collect();
    let named_paragraph_styles: BTreeMap<String, ParagraphProperties> = style_catalog
        .automatic
        .iter()
        .filter(|((family, _), style)| *family == StyleFamily::Paragraph && style.named)
        .map(|((_, name), style)| {
            (
                name.clone(),
                ParagraphProperties {
                    alignment: style.alignment,
                    ..style.paragraph_properties.clone()
                },
            )
        })
        .collect();
    let document = build_document(
        expected_version,
        &paragraphs,
        &blocks,
        &notes,
        &bookmarks,
        &style_catalog.lists,
        &list_overrides,
        &drawings,
        &anchored_drawings,
        &shapes,
        &groups,
        &comments,
        &named_styles,
        &named_paragraph_styles,
        &style_catalog.defaults,
        salt,
        &mut reporter,
    )?;
    Ok(OdtImport {
        document,
        report: reporter.finish(),
    })
}

#[allow(clippy::too_many_arguments)]
fn start_list(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_lists: &mut Vec<OpenList>,
    open_list_items: &[OpenListItem],
    list_count: &mut usize,
    list_instances: &mut usize,
    list_styles: &ListStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if let Some(parent) = open_lists.last()
        && open_list_items
            .last()
            .is_none_or(|item| item.depth != parent.depth + 1 || depth != item.depth + 1)
    {
        return Err(OdfError::MalformedContent);
    }
    *list_count = checked_increment(*list_count)?;
    enforce("odf_content_lists", *list_count, limits.max_lists)?;
    let list_depth = open_lists
        .len()
        .checked_add(1)
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_list_depth", list_depth, limits.max_list_depth)?;
    let mut explicit_style = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"style-name" {
            if explicit_style.is_some() {
                return Err(OdfError::MalformedContent);
            }
            explicit_style = Some(decode_attribute(&attribute)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Text
            && matches!(local.as_ref(), b"continue-list" | b"continue-numbering")
        {
            reporter.report("odf.list.continuation".to_owned(), ModelOutcome::Degraded);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let inherited_style = open_lists.last().and_then(|list| list.style_name.clone());
    let style_name = explicit_style.or(inherited_style);
    match style_name.as_deref() {
        Some(name) if list_styles.contains_key(name) => {}
        Some(_) => reporter.report(
            "odf.list-style.unresolved".to_owned(),
            ModelOutcome::Degraded,
        ),
        None => reporter.report(
            "odf.list-style.defaulted".to_owned(),
            ModelOutcome::Degraded,
        ),
    }
    let (instance, level) = if let Some(parent) = open_lists.first() {
        let level = u8::try_from(open_lists.len()).map_err(|_| OdfError::MalformedContent)?;
        (parent.instance, level)
    } else {
        let instance = *list_instances;
        *list_instances = list_instances
            .checked_add(1)
            .ok_or(OdfError::MalformedContent)?;
        (instance, 0)
    };
    open_lists.push(OpenList {
        depth,
        instance,
        level,
        style_name,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_list_item(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_lists: &[OpenList],
    open_list_items: &mut Vec<OpenListItem>,
    list_overrides: &mut BTreeMap<(usize, u8), u16>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let Some(list) = open_lists.last() else {
        return Err(OdfError::MalformedContent);
    };
    if depth != list.depth + 1 {
        return Err(OdfError::MalformedContent);
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"start-value" {
            match decode_attribute(&attribute)?
                .parse::<u16>()
                .ok()
                .filter(|value| *value >= 1)
            {
                Some(value) => {
                    let value = value.min(32_767);
                    match list_overrides.entry((list.instance, list.level)) {
                        std::collections::btree_map::Entry::Vacant(entry) => {
                            entry.insert(value);
                        }
                        std::collections::btree_map::Entry::Occupied(entry) => {
                            if *entry.get() != value {
                                reporter.report(
                                    "odf.list.item-override".to_owned(),
                                    ModelOutcome::Degraded,
                                );
                            }
                        }
                    }
                }
                None => {
                    reporter.report("odf.list.item-override".to_owned(), ModelOutcome::Degraded);
                }
            }
        } else if namespace_kind(&namespace) == NamespaceKind::Text
            && local.as_ref() == b"style-override"
        {
            reporter.report("odf.list.item-override".to_owned(), ModelOutcome::Degraded);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    open_list_items.push(OpenListItem {
        depth,
        first_paragraph: true,
    });
    Ok(())
}

fn list_numbering(
    paragraph_depth: usize,
    open_lists: &[OpenList],
    open_list_items: &mut [OpenListItem],
) -> Result<Option<ListParagraphDraft>, OdfError> {
    let Some(list) = open_lists.last() else {
        return Ok(None);
    };
    let item = open_list_items
        .last_mut()
        .ok_or(OdfError::MalformedContent)?;
    if item.depth != list.depth + 1 || paragraph_depth != item.depth + 1 {
        return Err(OdfError::MalformedContent);
    }
    if !item.first_paragraph {
        return Ok(None);
    }
    item.first_paragraph = false;
    Ok(Some(ListParagraphDraft {
        instance: list.instance,
        level: list.level,
        style_name: list.style_name.clone(),
    }))
}

fn floating_anchor_rels(anchor_type: &str) -> Option<(HorizontalAnchor, VerticalAnchor)> {
    match anchor_type {
        "page" => Some((HorizontalAnchor::Page, VerticalAnchor::Page)),
        "paragraph" => Some((HorizontalAnchor::Column, VerticalAnchor::Paragraph)),
        _ => None,
    }
}

fn resolve_horizontal_align(style: &OdfStyle, reporter: &mut Reporter) -> Option<HorizontalAlign> {
    match style.graphic_horizontal_pos.as_deref() {
        None | Some("from-left") => None,
        Some("left") => Some(HorizontalAlign::Left),
        Some("center") => Some(HorizontalAlign::Center),
        Some("right") => Some(HorizontalAlign::Right),
        Some("inside") => Some(HorizontalAlign::Inside),
        Some("outside") => Some(HorizontalAlign::Outside),
        Some(_) => {
            reporter.report(
                "odf.style.graphic-horizontal-pos".to_owned(),
                ModelOutcome::Degraded,
            );
            None
        }
    }
}

fn resolve_horizontal_rel(
    style: &OdfStyle,
    fallback: HorizontalAnchor,
    reporter: &mut Reporter,
) -> HorizontalAnchor {
    match style.graphic_horizontal_rel.as_deref() {
        None => fallback,
        Some("page") => HorizontalAnchor::Page,
        Some("page-content") | Some("paragraph-content") => HorizontalAnchor::Margin,
        Some("page-start-margin") | Some("paragraph-start-margin") => HorizontalAnchor::LeftMargin,
        Some("page-end-margin") | Some("paragraph-end-margin") => HorizontalAnchor::RightMargin,
        Some("paragraph") => HorizontalAnchor::Column,
        Some("char") => HorizontalAnchor::Character,
        Some(_) => {
            reporter.report(
                "odf.style.graphic-horizontal-rel".to_owned(),
                ModelOutcome::Degraded,
            );
            fallback
        }
    }
}

fn resolve_vertical_align(style: &OdfStyle, reporter: &mut Reporter) -> Option<VerticalAlign> {
    match style.graphic_vertical_pos.as_deref() {
        None | Some("from-top") => None,
        Some("top") => Some(VerticalAlign::Top),
        Some("middle") => Some(VerticalAlign::Center),
        Some("bottom") => Some(VerticalAlign::Bottom),
        Some(_) => {
            reporter.report(
                "odf.style.graphic-vertical-pos".to_owned(),
                ModelOutcome::Degraded,
            );
            None
        }
    }
}

fn resolve_vertical_rel(
    style: &OdfStyle,
    fallback: VerticalAnchor,
    reporter: &mut Reporter,
) -> VerticalAnchor {
    match style.graphic_vertical_rel.as_deref() {
        None => fallback,
        Some("page") => VerticalAnchor::Page,
        Some("page-content") => VerticalAnchor::Margin,
        Some("paragraph") | Some("paragraph-content") | Some("text") => VerticalAnchor::Paragraph,
        Some("line") | Some("baseline") | Some("char") => VerticalAnchor::Line,
        Some(_) => {
            reporter.report(
                "odf.style.graphic-vertical-rel".to_owned(),
                ModelOutcome::Degraded,
            );
            fallback
        }
    }
}

fn resolve_graphic_wrap(style: &OdfStyle, reporter: &mut Reporter) -> (WrapMode, bool) {
    match style.graphic_wrap.as_deref() {
        None | Some("parallel") => (WrapMode::Square, false),
        Some("none") => (WrapMode::TopAndBottom, false),
        Some("run-through") => (
            WrapMode::None,
            style.graphic_run_through.as_deref() == Some("background"),
        ),
        Some("left" | "right" | "dynamic" | "biggest") => {
            reporter.report(
                "odf.style.graphic-wrap-side".to_owned(),
                ModelOutcome::Degraded,
            );
            (WrapMode::Square, false)
        }
        Some(_) => {
            reporter.report("odf.style.graphic-wrap".to_owned(), ModelOutcome::Degraded);
            (WrapMode::Square, false)
        }
    }
}

fn draw_shape_geometry(name: &ResolvedName) -> Option<ShapeGeometry> {
    if name.namespace != NamespaceKind::Draw {
        return None;
    }
    match name.local.as_slice() {
        b"rect" => Some(ShapeGeometry::Rectangle),
        b"ellipse" => Some(ShapeGeometry::Ellipse),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct DrawDefs<'a> {
    gradients: &'a Gradients,
    dashes: &'a DashDefs,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ResolvedStroke {
    color: RgbColor,
    width_emu: i64,
    dash: Option<DashStyle>,
}

fn resolve_shape_fill(
    style: &OdfStyle,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Option<Fill> {
    match style.graphic_fill.as_deref() {
        Some("solid") => {
            let Some(color) = style.graphic_fill_color else {
                reporter.report("odf.draw.shape-fill".to_owned(), ModelOutcome::Degraded);
                return None;
            };
            Some(Fill::Solid(rgb_to_rgba(color)))
        }
        Some("gradient") => {
            let gradient = style
                .graphic_fill_gradient_name
                .as_deref()
                .and_then(|name| defs.gradients.get(name));
            let Some(gradient) = gradient else {
                reporter.report("odf.draw.shape-fill".to_owned(), ModelOutcome::Degraded);
                return None;
            };
            Some(Fill::Gradient {
                stops: vec![
                    GradientStop {
                        position: 0,
                        color: rgb_to_rgba(gradient.start_color),
                    },
                    GradientStop {
                        position: 100_000,
                        color: rgb_to_rgba(gradient.end_color),
                    },
                ],
                kind: match gradient.kind {
                    OdfGradientKind::Linear => GradientKind::Linear {
                        angle: gradient.angle_tenths * 6000,
                    },
                    OdfGradientKind::Radial => GradientKind::Radial,
                },
            })
        }
        None | Some("none") => None,
        Some(_) => {
            reporter.report("odf.draw.shape-fill".to_owned(), ModelOutcome::Degraded);
            None
        }
    }
}

const fn rgb_to_rgba(color: RgbColor) -> Rgba {
    Rgba {
        r: color.r,
        g: color.g,
        b: color.b,
        a: 255,
    }
}

fn resolve_shape_stroke(
    style: &OdfStyle,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Option<ResolvedStroke> {
    let dashed = match style.graphic_stroke.as_deref() {
        Some("solid") => false,
        Some("dash") => true,
        None | Some("none") => return None,
        Some(_) => {
            reporter.report("odf.draw.shape-stroke".to_owned(), ModelOutcome::Degraded);
            return None;
        }
    };
    let Some(color) = style.graphic_stroke_color else {
        reporter.report("odf.draw.shape-stroke".to_owned(), ModelOutcome::Degraded);
        return None;
    };
    let dash = if dashed {
        match style
            .graphic_stroke_dash_name
            .as_deref()
            .and_then(|name| defs.dashes.get(name))
        {
            Some(def) => Some(dash_style_from_def(def)),
            None => {
                reporter.report(
                    "odf.draw.stroke-dash-unresolved".to_owned(),
                    ModelOutcome::Degraded,
                );
                None
            }
        }
    } else {
        None
    };
    Some(ResolvedStroke {
        color,
        width_emu: style.graphic_stroke_width.unwrap_or(0),
        dash,
    })
}

fn resolve_graphic_mirror(style: &OdfStyle, reporter: &mut Reporter) -> (bool, bool) {
    let Some(value) = style.graphic_mirror.as_deref() else {
        return (false, false);
    };
    let mut flip_h = false;
    let mut flip_v = false;
    let mut clean = true;
    for token in value.split_whitespace() {
        match token {
            "horizontal" => flip_h = true,
            "vertical" => flip_v = true,
            _ => clean = false,
        }
    }
    if !clean {
        reporter.report(
            "odf.style.graphic-mirror-deferred".to_owned(),
            ModelOutcome::Degraded,
        );
        return (false, false);
    }
    (flip_h, flip_v)
}

#[allow(clippy::too_many_arguments)]
fn build_shape_draft(
    reader: &NsReader<&[u8]>,
    shape: &BytesStart<'_>,
    geometry: ShapeGeometry,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Result<Option<ShapeDraft>, OdfError> {
    let mut width_emu = None;
    let mut height_emu = None;
    let mut anchor_type: Option<String> = None;
    let mut x_emu: Option<i64> = None;
    let mut y_emu: Option<i64> = None;
    let mut offset_clamped = false;
    let mut z_index: Option<u32> = None;
    let mut style_name: Option<String> = None;
    for attribute in shape.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Svg => match local.as_ref() {
                b"width" => width_emu = parse_emu(&decode_attribute(&attribute)?),
                b"height" => height_emu = parse_emu(&decode_attribute(&attribute)?),
                b"x" => {
                    x_emu = parse_emu(&decode_attribute(&attribute)?);
                    offset_clamped |= x_emu.is_none();
                }
                b"y" => {
                    y_emu = parse_emu(&decode_attribute(&attribute)?);
                    offset_clamped |= y_emu.is_none();
                }
                _ => {}
            },
            NamespaceKind::Text if local.as_ref() == b"anchor-type" => {
                anchor_type = Some(decode_attribute(&attribute)?);
            }
            NamespaceKind::Draw => match local.as_ref() {
                b"z-index" => {
                    z_index = decode_attribute(&attribute)?
                        .parse::<i64>()
                        .ok()
                        .map(|value| value.clamp(0, i64::from(u32::MAX)) as u32);
                }
                b"style-name" => style_name = Some(decode_attribute(&attribute)?),
                _ => {}
            },
            _ => {}
        }
    }
    let Some((horizontal_rel, vertical_rel)) =
        anchor_type.as_deref().and_then(floating_anchor_rels)
    else {
        reporter.report("odf.draw.shape-anchor".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    };
    let (Some(width_emu), Some(height_emu)) = (width_emu, height_emu) else {
        reporter.report(
            "odf.draw.shape-extent-missing".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(None);
    };
    if offset_clamped {
        reporter.report(
            "odf.draw.anchor-offset-clamped".to_owned(),
            ModelOutcome::Degraded,
        );
    }
    let style = style_name
        .as_deref()
        .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.to_owned())));
    let (wrap, behind_doc) = style
        .map(|style| resolve_graphic_wrap(style, reporter))
        .unwrap_or((WrapMode::Square, false));
    let fill = style.and_then(|style| resolve_shape_fill(style, defs, reporter));
    let stroke = style.and_then(|style| resolve_shape_stroke(style, defs, reporter));
    Ok(Some(ShapeDraft {
        geometry,
        horizontal_rel,
        vertical_rel,
        horizontal_offset_emu: x_emu.unwrap_or(0),
        vertical_offset_emu: y_emu.unwrap_or(0),
        relative_height: z_index,
        width_emu,
        height_emu,
        wrap,
        behind_doc,
        fill,
        stroke,
        flip_h: false,
        flip_v: false,
    }))
}

#[allow(clippy::too_many_arguments)]
fn build_line_draft(
    reader: &NsReader<&[u8]>,
    line: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Result<Option<ShapeDraft>, OdfError> {
    let mut x1 = None;
    let mut y1 = None;
    let mut x2 = None;
    let mut y2 = None;
    let mut anchor_type: Option<String> = None;
    let mut z_index: Option<u32> = None;
    let mut style_name: Option<String> = None;
    for attribute in line.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Svg => match local.as_ref() {
                b"x1" => x1 = parse_emu(&decode_attribute(&attribute)?),
                b"y1" => y1 = parse_emu(&decode_attribute(&attribute)?),
                b"x2" => x2 = parse_emu(&decode_attribute(&attribute)?),
                b"y2" => y2 = parse_emu(&decode_attribute(&attribute)?),
                _ => {}
            },
            NamespaceKind::Text if local.as_ref() == b"anchor-type" => {
                anchor_type = Some(decode_attribute(&attribute)?);
            }
            NamespaceKind::Draw => match local.as_ref() {
                b"z-index" => {
                    z_index = decode_attribute(&attribute)?
                        .parse::<i64>()
                        .ok()
                        .map(|value| value.clamp(0, i64::from(u32::MAX)) as u32);
                }
                b"style-name" => style_name = Some(decode_attribute(&attribute)?),
                _ => {}
            },
            _ => {}
        }
    }
    let Some((horizontal_rel, vertical_rel)) =
        anchor_type.as_deref().and_then(floating_anchor_rels)
    else {
        reporter.report("odf.draw.shape-anchor".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    };
    let (Some(x1), Some(y1), Some(x2), Some(y2)) = (x1, y1, x2, y2) else {
        reporter.report(
            "odf.draw.line-endpoint-missing".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(None);
    };
    let offset_x = x1.min(x2);
    let offset_y = y1.min(y2);
    let width_emu = (x2 - x1).abs();
    let height_emu = (y2 - y1).abs();
    let style = style_name
        .as_deref()
        .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.to_owned())));
    let (wrap, behind_doc) = style
        .map(|style| resolve_graphic_wrap(style, reporter))
        .unwrap_or((WrapMode::Square, false));
    let stroke = style.and_then(|style| resolve_shape_stroke(style, defs, reporter));
    Ok(Some(ShapeDraft {
        geometry: ShapeGeometry::Line,
        horizontal_rel,
        vertical_rel,
        horizontal_offset_emu: offset_x,
        vertical_offset_emu: offset_y,
        relative_height: z_index,
        width_emu,
        height_emu,
        wrap,
        behind_doc,
        fill: None,
        stroke,
        flip_h: x1 > x2,
        flip_v: y1 > y2,
    }))
}

#[allow(clippy::too_many_arguments)]
fn consume_shape_subtree(
    reader: &mut NsReader<&[u8]>,
    shape_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let mut sub_depth = 0_usize;
    let mut buffer = Vec::new();
    let mut body_dropped = false;
    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof | Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce(
                    "odf_content_xml_depth",
                    shape_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    limits.max_xml_depth,
                )?;
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    skip_active_subtree(
                        reader,
                        limits,
                        shape_depth
                            .checked_add(sub_depth)
                            .ok_or(OdfError::MalformedContent)?,
                        elements,
                        attributes,
                        attribute_bytes,
                        cancellation,
                    )?;
                    sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                } else {
                    body_dropped = true;
                }
            }
            Event::Empty(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                body_dropped = true;
            }
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
            }
            Event::Text(text) => {
                if text
                    .into_inner()
                    .iter()
                    .any(|byte| !byte.is_ascii_whitespace())
                {
                    body_dropped = true;
                }
            }
            _ => {}
        }
        buffer.clear();
    }
    if body_dropped {
        reporter.report("odf.draw.shape-body".to_owned(), ModelOutcome::Degraded);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn parse_draw_shape(
    reader: &mut NsReader<&[u8]>,
    shape: &BytesStart<'_>,
    geometry: ShapeGeometry,
    shape_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Option<ShapeDraft>, OdfError> {
    let draft = build_shape_draft(
        reader,
        shape,
        geometry,
        limits,
        attributes,
        attribute_bytes,
        automatic_styles,
        defs,
        reporter,
    )?;
    consume_shape_subtree(
        reader,
        shape_depth,
        limits,
        elements,
        attributes,
        attribute_bytes,
        cancellation,
        reporter,
    )?;
    Ok(draft)
}

#[allow(clippy::too_many_arguments)]
fn parse_draw_line(
    reader: &mut NsReader<&[u8]>,
    line: &BytesStart<'_>,
    line_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Option<ShapeDraft>, OdfError> {
    let draft = build_line_draft(
        reader,
        line,
        limits,
        attributes,
        attribute_bytes,
        automatic_styles,
        defs,
        reporter,
    )?;
    consume_shape_subtree(
        reader,
        line_depth,
        limits,
        elements,
        attributes,
        attribute_bytes,
        cancellation,
        reporter,
    )?;
    Ok(draft)
}

#[allow(clippy::too_many_arguments)]
fn read_group_box_child(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    geometry: ShapeGeometry,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Result<Option<GroupChildDraft>, OdfError> {
    let mut x = None;
    let mut y = None;
    let mut width = None;
    let mut height = None;
    let mut style_name: Option<String> = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Svg => match local.as_ref() {
                b"x" => x = parse_emu(&decode_attribute(&attribute)?),
                b"y" => y = parse_emu(&decode_attribute(&attribute)?),
                b"width" => width = parse_emu(&decode_attribute(&attribute)?),
                b"height" => height = parse_emu(&decode_attribute(&attribute)?),
                _ => {}
            },
            NamespaceKind::Draw if local.as_ref() == b"style-name" => {
                style_name = Some(decode_attribute(&attribute)?);
            }
            _ => {}
        }
    }
    let (Some(x), Some(y), Some(width), Some(height)) = (x, y, width, height) else {
        reporter.report(
            "odf.draw.group-child-coord".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(None);
    };
    let style = style_name
        .as_deref()
        .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.to_owned())));
    let fill = style.and_then(|style| resolve_shape_fill(style, defs, reporter));
    let stroke = style.and_then(|style| resolve_shape_stroke(style, defs, reporter));
    Ok(Some(GroupChildDraft::Shape(GroupShapeDraft {
        geometry,
        abs_x_emu: x,
        abs_y_emu: y,
        width_emu: width,
        height_emu: height,
        fill,
        stroke,
        flip_h: false,
        flip_v: false,
    })))
}

#[allow(clippy::too_many_arguments)]
fn read_group_line_child(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Result<Option<GroupChildDraft>, OdfError> {
    let mut x1 = None;
    let mut y1 = None;
    let mut x2 = None;
    let mut y2 = None;
    let mut style_name: Option<String> = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Svg => match local.as_ref() {
                b"x1" => x1 = parse_emu(&decode_attribute(&attribute)?),
                b"y1" => y1 = parse_emu(&decode_attribute(&attribute)?),
                b"x2" => x2 = parse_emu(&decode_attribute(&attribute)?),
                b"y2" => y2 = parse_emu(&decode_attribute(&attribute)?),
                _ => {}
            },
            NamespaceKind::Draw if local.as_ref() == b"style-name" => {
                style_name = Some(decode_attribute(&attribute)?);
            }
            _ => {}
        }
    }
    let (Some(x1), Some(y1), Some(x2), Some(y2)) = (x1, y1, x2, y2) else {
        reporter.report(
            "odf.draw.group-child-coord".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(None);
    };
    let style = style_name
        .as_deref()
        .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.to_owned())));
    let stroke = style.and_then(|style| resolve_shape_stroke(style, defs, reporter));
    Ok(Some(GroupChildDraft::Shape(GroupShapeDraft {
        geometry: ShapeGeometry::Line,
        abs_x_emu: x1.min(x2),
        abs_y_emu: y1.min(y2),
        width_emu: (x2 - x1).abs(),
        height_emu: (y2 - y1).abs(),
        fill: None,
        stroke,
        flip_h: x1 > x2,
        flip_v: y1 > y2,
    })))
}

#[allow(clippy::too_many_arguments)]
fn parse_draw_group(
    reader: &mut NsReader<&[u8]>,
    group: &BytesStart<'_>,
    group_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Option<GroupDraft>, OdfError> {
    let mut anchor_type: Option<String> = None;
    let mut z_index: Option<u32> = None;
    let mut style_name: Option<String> = None;
    for attribute in group.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Text if local.as_ref() == b"anchor-type" => {
                anchor_type = Some(decode_attribute(&attribute)?);
            }
            NamespaceKind::Draw => match local.as_ref() {
                b"z-index" => {
                    z_index = decode_attribute(&attribute)?
                        .parse::<i64>()
                        .ok()
                        .map(|value| value.clamp(0, i64::from(u32::MAX)) as u32);
                }
                b"style-name" => style_name = Some(decode_attribute(&attribute)?),
                b"transform" => {
                    reporter.report(
                        "odf.draw.group-transform".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
                _ => {}
            },
            _ => {}
        }
    }
    let (wrap, behind_doc) = style_name
        .as_deref()
        .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.to_owned())))
        .map(|style| resolve_graphic_wrap(style, reporter))
        .unwrap_or((WrapMode::Square, false));

    let children = parse_group_children(
        reader,
        group_depth,
        0,
        limits,
        elements,
        attributes,
        attribute_bytes,
        text_bytes,
        automatic_styles,
        defs,
        cancellation,
        reporter,
    )?;
    if children.is_empty() {
        reporter.report("odf.draw.group-empty".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    }
    let Some((min_x, min_y, max_x, max_y)) = group_children_bbox(&children) else {
        reporter.report("odf.draw.group-empty".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    };
    if max_x - min_x > MAX_EMU || max_y - min_y > MAX_EMU {
        reporter.report(
            "odf.draw.group-oversized".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(None);
    }
    let Some((horizontal_rel, vertical_rel)) =
        anchor_type.as_deref().and_then(floating_anchor_rels)
    else {
        reporter.report("odf.draw.group-anchor".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    };
    Ok(Some(GroupDraft {
        horizontal_rel,
        vertical_rel,
        relative_height: z_index,
        wrap,
        behind_doc,
        children,
    }))
}

#[allow(clippy::too_many_arguments)]
fn parse_group_children(
    reader: &mut NsReader<&[u8]>,
    group_depth: usize,
    nesting_depth: u32,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Vec<GroupChildDraft>, OdfError> {
    let child_depth = group_depth
        .checked_add(1)
        .ok_or(OdfError::MalformedContent)?;
    let mut children: Vec<GroupChildDraft> = Vec::new();
    let mut buffer = Vec::new();
    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        let (element, is_start) = match event {
            Event::Eof | Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => (element, true),
            Event::Empty(element) => (element, false),
            Event::End(_) => break,
            _ => {
                buffer.clear();
                continue;
            }
        };
        *elements = checked_increment(*elements)?;
        enforce(
            "odf_content_xml_elements",
            *elements,
            limits.max_xml_elements,
        )?;
        enforce("odf_content_xml_depth", child_depth, limits.max_xml_depth)?;
        validate_name(&element, limits)?;
        let name = resolved_name(reader, &element);
        if is_active(&name) {
            reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
            count_attributes_only(&element, attributes, attribute_bytes, limits)?;
            if is_start {
                skip_active_subtree(
                    reader,
                    limits,
                    child_depth,
                    elements,
                    attributes,
                    attribute_bytes,
                    cancellation,
                )?;
            }
            buffer.clear();
            continue;
        }
        let child = if let Some(geometry) = draw_shape_geometry(&name) {
            read_group_box_child(
                reader,
                &element,
                geometry,
                limits,
                attributes,
                attribute_bytes,
                automatic_styles,
                defs,
                reporter,
            )?
        } else if is_name(&name, NamespaceKind::Draw, b"line") {
            read_group_line_child(
                reader,
                &element,
                limits,
                attributes,
                attribute_bytes,
                automatic_styles,
                defs,
                reporter,
            )?
        } else if is_name(&name, NamespaceKind::Draw, b"g") {
            for attribute in element.attributes() {
                let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                count_attribute(&attribute, attributes, attribute_bytes, limits)?;
                let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
                if namespace_kind(&namespace) == NamespaceKind::Draw
                    && local.as_ref() == b"transform"
                {
                    reporter.report(
                        "odf.draw.group-transform".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
            }
            if nesting_depth >= MAX_GROUP_DEPTH {
                reporter.report("odf.draw.group-depth".to_owned(), ModelOutcome::Degraded);
                if is_start {
                    consume_shape_subtree(
                        reader,
                        child_depth,
                        limits,
                        elements,
                        attributes,
                        attribute_bytes,
                        cancellation,
                        reporter,
                    )?;
                }
                buffer.clear();
                continue;
            }
            if is_start {
                let nested = parse_group_children(
                    reader,
                    child_depth,
                    nesting_depth + 1,
                    limits,
                    elements,
                    attributes,
                    attribute_bytes,
                    text_bytes,
                    automatic_styles,
                    defs,
                    cancellation,
                    reporter,
                )?;
                if nested.is_empty() {
                    reporter.report("odf.draw.group-empty".to_owned(), ModelOutcome::Degraded);
                } else {
                    children.push(GroupChildDraft::Group(nested));
                }
            } else {
                reporter.report("odf.draw.group-empty".to_owned(), ModelOutcome::Degraded);
            }
            buffer.clear();
            continue;
        } else if is_name(&name, NamespaceKind::Draw, b"frame") {
            let (mut fx, mut fy, mut fw, mut fh) = (None, None, None, None);
            for attribute in element.attributes() {
                let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
                if namespace_kind(&namespace) == NamespaceKind::Svg {
                    match local.as_ref() {
                        b"x" => fx = parse_emu(&decode_attribute(&attribute)?),
                        b"y" => fy = parse_emu(&decode_attribute(&attribute)?),
                        b"width" => fw = parse_emu(&decode_attribute(&attribute)?),
                        b"height" => fh = parse_emu(&decode_attribute(&attribute)?),
                        _ => {}
                    }
                }
            }
            let image = if is_start {
                match parse_draw_frame(
                    reader,
                    &element,
                    child_depth,
                    limits,
                    elements,
                    attributes,
                    attribute_bytes,
                    text_bytes,
                    automatic_styles,
                    cancellation,
                    reporter,
                )? {
                    Some(FrameContent::Image(image)) => {
                        Some((image.part_name, image.media_type, image.descr))
                    }
                    Some(FrameContent::AnchoredImage(anchored)) => {
                        Some((anchored.part_name, anchored.media_type, anchored.descr))
                    }
                    Some(FrameContent::TextBox(_)) | None => None,
                }
            } else {
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                None
            };
            match image {
                Some((part_name, media_type, descr)) => {
                    if let (Some(x), Some(y), Some(width), Some(height)) = (fx, fy, fw, fh) {
                        children.push(GroupChildDraft::Picture(GroupPictureDraft {
                            abs_x_emu: x,
                            abs_y_emu: y,
                            width_emu: width,
                            height_emu: height,
                            part_name,
                            media_type,
                            descr,
                        }));
                    } else {
                        reporter.report(
                            "odf.draw.group-child-coord".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                }
                None => {
                    reporter.report("odf.draw.group-content".to_owned(), ModelOutcome::Degraded);
                }
            }
            buffer.clear();
            continue;
        } else {
            count_attributes_only(&element, attributes, attribute_bytes, limits)?;
            reporter.report("odf.draw.group-content".to_owned(), ModelOutcome::Degraded);
            None
        };
        if let Some(child) = child {
            children.push(child);
        }
        if is_start {
            consume_shape_subtree(
                reader,
                child_depth,
                limits,
                elements,
                attributes,
                attribute_bytes,
                cancellation,
                reporter,
            )?;
        }
        buffer.clear();
    }
    Ok(children)
}

fn group_children_bbox(children: &[GroupChildDraft]) -> Option<(i64, i64, i64, i64)> {
    let mut bounds: Option<(i64, i64, i64, i64)> = None;
    for child in children {
        let (min_x, min_y, max_x, max_y) = match child {
            GroupChildDraft::Shape(shape) => (
                shape.abs_x_emu,
                shape.abs_y_emu,
                shape.abs_x_emu + shape.width_emu,
                shape.abs_y_emu + shape.height_emu,
            ),
            GroupChildDraft::Picture(picture) => (
                picture.abs_x_emu,
                picture.abs_y_emu,
                picture.abs_x_emu + picture.width_emu,
                picture.abs_y_emu + picture.height_emu,
            ),
            GroupChildDraft::Group(nested) => group_children_bbox(nested)?,
        };
        bounds = Some(match bounds {
            None => (min_x, min_y, max_x, max_y),
            Some((bx0, by0, bx1, by1)) => (
                bx0.min(min_x),
                by0.min(min_y),
                bx1.max(max_x),
                by1.max(max_y),
            ),
        });
    }
    bounds
}

#[allow(clippy::too_many_arguments)]
fn parse_draw_frame(
    reader: &mut NsReader<&[u8]>,
    frame: &BytesStart<'_>,
    frame_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Option<FrameContent>, OdfError> {
    let mut width_emu = None;
    let mut height_emu = None;
    let mut anchor_type: Option<String> = None;
    let mut x_emu: Option<i64> = None;
    let mut y_emu: Option<i64> = None;
    let mut z_index: Option<u32> = None;
    let mut graphic_style_name: Option<String> = None;
    for attribute in frame.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Svg => match local.as_ref() {
                b"width" => width_emu = parse_emu(&decode_attribute(&attribute)?),
                b"height" => height_emu = parse_emu(&decode_attribute(&attribute)?),
                b"x" => x_emu = parse_emu(&decode_attribute(&attribute)?),
                b"y" => y_emu = parse_emu(&decode_attribute(&attribute)?),
                _ => {}
            },
            NamespaceKind::Text if local.as_ref() == b"anchor-type" => {
                anchor_type = Some(decode_attribute(&attribute)?);
            }
            NamespaceKind::Draw => match local.as_ref() {
                b"z-index" => {
                    z_index = decode_attribute(&attribute)?
                        .parse::<i64>()
                        .ok()
                        .map(|value| value.clamp(0, i64::from(u32::MAX)) as u32);
                }
                b"style-name" => graphic_style_name = Some(decode_attribute(&attribute)?),
                b"transform" => {
                    reporter.report(
                        "odf.draw.frame-transform-deferred".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
                _ => {}
            },
            _ => {}
        }
    }

    let mut href: Option<String> = None;
    let mut descr: Option<String> = None;
    let mut capture_depth: Option<usize> = None;
    let mut descr_text = String::new();
    let mut reported_unsupported = false;
    let mut text_box: Option<String> = None;
    let mut box_depth: Option<usize> = None;
    let mut box_dropped = false;
    let mut sub_depth = 0_usize;
    let mut buffer = Vec::new();

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => return Err(OdfError::MalformedContent),
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce(
                    "odf_content_xml_depth",
                    frame_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    limits.max_xml_depth,
                )?;
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    skip_active_subtree(
                        reader,
                        limits,
                        frame_depth
                            .checked_add(sub_depth)
                            .ok_or(OdfError::MalformedContent)?,
                        elements,
                        attributes,
                        attribute_bytes,
                        cancellation,
                    )?;
                    sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    buffer.clear();
                    continue;
                } else if is_name(&name, NamespaceKind::Draw, b"image")
                    && box_depth.is_none_or(|depth| sub_depth <= depth)
                {
                    if href.is_none() {
                        href = read_href(reader, &element, attributes, attribute_bytes, limits)?;
                    } else {
                        count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    }
                } else if is_name(&name, NamespaceKind::Draw, b"text-box") && text_box.is_none() {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    text_box = Some(String::new());
                    box_depth = Some(sub_depth);
                } else if box_depth.is_some_and(|depth| sub_depth > depth)
                    && name.namespace == NamespaceKind::Text
                    && matches!(name.local.as_slice(), b"p" | b"h")
                {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    if let Some(body) = &mut text_box
                        && !body.is_empty()
                        && push_bounded_text(body, "\n", MAX_COMMENT_BODY_BYTES)
                    {
                        box_dropped = true;
                    }
                } else if capture_depth.is_none() && is_svg_title_or_desc(&name) {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    capture_depth = Some(sub_depth);
                } else {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    if !reported_unsupported {
                        reported_unsupported = true;
                        reporter
                            .report("odf.draw.frame-content".to_owned(), ModelOutcome::Degraded);
                    }
                }
            }
            Event::Empty(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                }
                if let Some(body) = text_box
                    .as_mut()
                    .filter(|_| box_depth.is_some_and(|depth| sub_depth > depth))
                {
                    if is_name(&name, NamespaceKind::Text, b"s") {
                        let mut count = 1_usize;
                        for attribute in element.attributes() {
                            let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                            count_attribute(&attribute, attributes, attribute_bytes, limits)?;
                            let (namespace, local) =
                                reader.resolver().resolve_attribute(attribute.key);
                            if namespace_kind(&namespace) == NamespaceKind::Text
                                && local.as_ref() == b"c"
                            {
                                count = decode_attribute(&attribute)?
                                    .parse()
                                    .map_err(|_| OdfError::MalformedContent)?;
                                if count == 0 {
                                    return Err(OdfError::MalformedContent);
                                }
                            }
                        }
                        enforce("odf_content_space_repeat", count, limits.max_space_repeat)?;
                        if push_bounded_text(body, &" ".repeat(count), MAX_COMMENT_BODY_BYTES) {
                            box_dropped = true;
                        }
                    } else if is_name(&name, NamespaceKind::Text, b"tab")
                        || is_name(&name, NamespaceKind::Text, b"line-break")
                    {
                        count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                        let whitespace = if name.local.as_slice() == b"tab" {
                            "\t"
                        } else {
                            "\n"
                        };
                        if push_bounded_text(body, whitespace, MAX_COMMENT_BODY_BYTES) {
                            box_dropped = true;
                        }
                    } else {
                        count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    }
                } else if is_name(&name, NamespaceKind::Draw, b"image") && href.is_none() {
                    href = read_href(reader, &element, attributes, attribute_bytes, limits)?;
                } else {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                }
            }
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                if capture_depth == Some(sub_depth) {
                    capture_depth = None;
                    let trimmed = descr_text.trim();
                    if descr.is_none() && !trimmed.is_empty() {
                        descr = Some(trimmed.to_owned());
                    }
                    descr_text.clear();
                }
                if box_depth == Some(sub_depth) {
                    box_depth = None;
                }
                sub_depth -= 1;
            }
            Event::Text(text) if capture_depth.is_some() => {
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                *text_bytes = text_bytes
                    .checked_add(value.len())
                    .ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
                if descr_text.len().saturating_add(value.len()) <= MAX_DESCR_BYTES {
                    descr_text.push_str(&value);
                }
            }
            Event::Text(text) if box_depth.is_some_and(|depth| sub_depth > depth) => {
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                *text_bytes = text_bytes
                    .checked_add(value.len())
                    .ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
                if let Some(body) = &mut text_box
                    && push_bounded_text(body, &value, MAX_COMMENT_BODY_BYTES)
                {
                    box_dropped = true;
                }
            }
            Event::CData(text) if box_depth.is_some_and(|depth| sub_depth > depth) => {
                let value = text.decode().map_err(|_| OdfError::MalformedContent)?;
                *text_bytes = text_bytes
                    .checked_add(value.len())
                    .ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
                if let Some(body) = &mut text_box
                    && push_bounded_text(body, &value, MAX_COMMENT_BODY_BYTES)
                {
                    box_dropped = true;
                }
            }
            Event::GeneralRef(reference) if box_depth.is_some_and(|depth| sub_depth > depth) => {
                let value = decode_reference(&reference)?;
                *text_bytes = text_bytes
                    .checked_add(value.len())
                    .ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
                if let Some(body) = &mut text_box
                    && push_bounded_text(body, &value, MAX_COMMENT_BODY_BYTES)
                {
                    box_dropped = true;
                }
            }
            _ => {}
        }
        buffer.clear();
    }

    if let Some(href) = href {
        if !is_safe_media_href(&href) {
            reporter.report_with_retention(
                "odf.draw.linked-image".to_owned(),
                ModelOutcome::Omitted,
                RetentionOutcome::Blocked,
            );
            return Ok(None);
        }
        let descr = descr.filter(|value| !value.is_empty() && value.len() <= MAX_DESCR_BYTES);
        if let Some(anchor) = anchor_type.as_deref() {
            if let Some((horizontal_rel, vertical_rel)) = floating_anchor_rels(anchor) {
                let graphic = graphic_style_name.as_deref().and_then(|name| {
                    automatic_styles.get(&(StyleFamily::Graphic, name.to_owned()))
                });
                let horizontal_rel = graphic
                    .map(|style| resolve_horizontal_rel(style, horizontal_rel, reporter))
                    .unwrap_or(horizontal_rel);
                let vertical_rel = graphic
                    .map(|style| resolve_vertical_rel(style, vertical_rel, reporter))
                    .unwrap_or(vertical_rel);
                let (wrap, behind_doc) = graphic
                    .map(|style| resolve_graphic_wrap(style, reporter))
                    .unwrap_or((WrapMode::Square, false));
                let distances = graphic
                    .map(|style| {
                        (
                            style.graphic_margin_top.unwrap_or(0),
                            style.graphic_margin_bottom.unwrap_or(0),
                            style.graphic_margin_left.unwrap_or(0),
                            style.graphic_margin_right.unwrap_or(0),
                        )
                    })
                    .unwrap_or((0, 0, 0, 0));
                let horizontal_align =
                    graphic.and_then(|style| resolve_horizontal_align(style, reporter));
                let vertical_align =
                    graphic.and_then(|style| resolve_vertical_align(style, reporter));
                let (flip_h, flip_v) = graphic
                    .map(|style| resolve_graphic_mirror(style, reporter))
                    .unwrap_or((false, false));
                let border = graphic.and_then(|style| style.graphic_border);
                if let (Some(width_emu), Some(height_emu)) = (width_emu, height_emu) {
                    let x_clamped = horizontal_align.is_none() && x_emu.is_none();
                    let y_clamped = vertical_align.is_none() && y_emu.is_none();
                    if x_clamped || y_clamped {
                        reporter.report(
                            "odf.draw.anchor-offset-clamped".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                    return Ok(Some(FrameContent::AnchoredImage(AnchoredDrawingDraft {
                        media_type: media_type_from_href(&href),
                        part_name: href,
                        width_emu,
                        height_emu,
                        descr,
                        horizontal_rel,
                        vertical_rel,
                        horizontal_offset_emu: x_emu.unwrap_or(0),
                        vertical_offset_emu: y_emu.unwrap_or(0),
                        horizontal_align,
                        vertical_align,
                        relative_height: z_index,
                        wrap,
                        behind_doc,
                        wrap_top_emu: distances.0,
                        wrap_bottom_emu: distances.1,
                        wrap_start_emu: distances.2,
                        wrap_end_emu: distances.3,
                        flip_h,
                        flip_v,
                        border,
                    })));
                }
                reporter.report(
                    "odf.draw.anchor-extent-missing".to_owned(),
                    ModelOutcome::Degraded,
                );
            } else if anchor != "as-char" {
                reporter.report(
                    "odf.draw.anchor-type-deferred".to_owned(),
                    ModelOutcome::Degraded,
                );
            }
        }
        return Ok(Some(FrameContent::Image(DrawingDraft {
            media_type: media_type_from_href(&href),
            part_name: href,
            width_emu,
            height_emu,
            descr,
        })));
    }
    if let Some(body) = text_box {
        if box_dropped {
            reporter.report(
                "odf.draw.text-box-truncated".to_owned(),
                ModelOutcome::Degraded,
            );
        }
        return Ok(Some(FrameContent::TextBox(TextBoxDraft {
            body,
            width_emu,
            height_emu,
        })));
    }
    reporter.report("odf.draw.image-missing".to_owned(), ModelOutcome::Omitted);
    Ok(None)
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum CommentCapture {
    Author,
    Date,
    Body,
}

fn push_bounded_text(buffer: &mut String, value: &str, cap: usize) -> bool {
    let mut dropped = false;
    for ch in value.chars() {
        if !is_xml_text_char(ch) {
            dropped = true;
            continue;
        }
        if buffer
            .len()
            .checked_add(ch.len_utf8())
            .is_none_or(|len| len > cap)
        {
            dropped = true;
            break;
        }
        buffer.push(ch);
    }
    dropped
}

#[allow(clippy::too_many_arguments)]
fn append_captured_text(
    kind: CommentCapture,
    value: &str,
    author: &mut String,
    date: &mut String,
    body: &mut String,
    body_cap: usize,
    text_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<bool, OdfError> {
    *text_bytes = text_bytes
        .checked_add(value.len())
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
    Ok(match kind {
        CommentCapture::Author => push_bounded_text(author, value, 255),
        CommentCapture::Date => push_bounded_text(date, value, 64),
        CommentCapture::Body => push_bounded_text(body, value, body_cap),
    })
}

#[allow(clippy::too_many_arguments)]
fn parse_annotation(
    reader: &mut NsReader<&[u8]>,
    annotation: &BytesStart<'_>,
    annotation_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    text_bytes: &mut usize,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<CommentDraft, OdfError> {
    count_attributes_only(annotation, attributes, attribute_bytes, limits)?;
    let mut author = String::new();
    let mut date = String::new();
    let mut body = String::new();
    let mut capture: Option<CommentCapture> = None;
    let mut capture_depth: Option<usize> = None;
    let mut reported_body_drop = false;
    let mut reported_unsupported = false;
    let mut sub_depth = 0_usize;
    let mut buffer = Vec::new();

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => return Err(OdfError::MalformedContent),
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce(
                    "odf_content_xml_depth",
                    annotation_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    limits.max_xml_depth,
                )?;
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    skip_active_subtree(
                        reader,
                        limits,
                        annotation_depth
                            .checked_add(sub_depth)
                            .ok_or(OdfError::MalformedContent)?,
                        elements,
                        attributes,
                        attribute_bytes,
                        cancellation,
                    )?;
                    sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    buffer.clear();
                    continue;
                }
                if capture.is_none() {
                    if is_name(&name, NamespaceKind::Dc, b"creator") {
                        capture = Some(CommentCapture::Author);
                        capture_depth = Some(sub_depth);
                    } else if is_name(&name, NamespaceKind::Dc, b"date") {
                        capture = Some(CommentCapture::Date);
                        capture_depth = Some(sub_depth);
                    } else if name.namespace == NamespaceKind::Text
                        && matches!(name.local.as_slice(), b"p" | b"h")
                    {
                        if !body.is_empty()
                            && !push_bounded_text(&mut body, " ", MAX_COMMENT_BODY_BYTES)
                        {
                            reported_body_drop = true;
                        }
                        capture = Some(CommentCapture::Body);
                        capture_depth = Some(sub_depth);
                    } else if !reported_unsupported {
                        reported_unsupported = true;
                        reporter.report(
                            "odf.annotation.unsupported-content".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                }
            }
            Event::Empty(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                }
                if capture == Some(CommentCapture::Body)
                    && is_name(&name, NamespaceKind::Text, b"s")
                {
                    let mut count = 1_usize;
                    for attribute in element.attributes() {
                        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
                        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
                        if namespace_kind(&namespace) == NamespaceKind::Text
                            && local.as_ref() == b"c"
                        {
                            count = decode_attribute(&attribute)?
                                .parse()
                                .map_err(|_| OdfError::MalformedContent)?;
                            if count == 0 {
                                return Err(OdfError::MalformedContent);
                            }
                        }
                    }
                    enforce("odf_content_space_repeat", count, limits.max_space_repeat)?;
                    if push_bounded_text(&mut body, &" ".repeat(count), MAX_COMMENT_BODY_BYTES) {
                        reported_body_drop = true;
                    }
                } else if capture == Some(CommentCapture::Body)
                    && (is_name(&name, NamespaceKind::Text, b"tab")
                        || is_name(&name, NamespaceKind::Text, b"line-break"))
                {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    let whitespace = if name.local.as_slice() == b"tab" {
                        "\t"
                    } else {
                        "\n"
                    };
                    if push_bounded_text(&mut body, whitespace, MAX_COMMENT_BODY_BYTES) {
                        reported_body_drop = true;
                    }
                } else {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                }
            }
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                if capture_depth == Some(sub_depth) {
                    capture = None;
                    capture_depth = None;
                }
                sub_depth -= 1;
            }
            Event::Text(text) => {
                let Some(kind) = capture else {
                    buffer.clear();
                    continue;
                };
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                let dropped = append_captured_text(
                    kind,
                    &value,
                    &mut author,
                    &mut date,
                    &mut body,
                    MAX_COMMENT_BODY_BYTES,
                    text_bytes,
                    limits,
                )?;
                if dropped && matches!(kind, CommentCapture::Body) {
                    reported_body_drop = true;
                }
            }
            Event::CData(text) => {
                let Some(kind) = capture else {
                    buffer.clear();
                    continue;
                };
                let value = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let dropped = append_captured_text(
                    kind,
                    &value,
                    &mut author,
                    &mut date,
                    &mut body,
                    MAX_COMMENT_BODY_BYTES,
                    text_bytes,
                    limits,
                )?;
                if dropped && matches!(kind, CommentCapture::Body) {
                    reported_body_drop = true;
                }
            }
            Event::GeneralRef(reference) => {
                let Some(kind) = capture else {
                    buffer.clear();
                    continue;
                };
                let value = decode_reference(&reference)?;
                let dropped = append_captured_text(
                    kind,
                    &value,
                    &mut author,
                    &mut date,
                    &mut body,
                    MAX_COMMENT_BODY_BYTES,
                    text_bytes,
                    limits,
                )?;
                if dropped && matches!(kind, CommentCapture::Body) {
                    reported_body_drop = true;
                }
            }
            _ => {}
        }
        buffer.clear();
    }

    if reported_body_drop {
        reporter.report(
            "odf.annotation.body-truncated".to_owned(),
            ModelOutcome::Degraded,
        );
    }
    Ok(CommentDraft {
        author: (!author.is_empty()).then_some(author),
        date: (!date.is_empty()).then_some(date),
        body,
    })
}

#[allow(clippy::too_many_arguments)]
fn parse_tracked_changes(
    reader: &mut NsReader<&[u8]>,
    element: &BytesStart<'_>,
    base_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    text_bytes: &mut usize,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<BTreeMap<String, RevisionMeta>, OdfError> {
    count_attributes_only(element, attributes, attribute_bytes, limits)?;
    let mut regions: BTreeMap<String, RevisionMeta> = BTreeMap::new();
    let mut current_id: Option<String> = None;
    let mut current_kind: Option<RevisionKind> = None;
    let mut author = String::new();
    let mut date = String::new();
    let mut deleted = String::new();
    let mut region_depth: Option<usize> = None;
    let mut capture: Option<CommentCapture> = None;
    let mut capture_depth: Option<usize> = None;
    let mut sub_depth = 0_usize;
    let mut buffer = Vec::new();

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => return Err(OdfError::MalformedContent),
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce(
                    "odf_content_xml_depth",
                    base_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    limits.max_xml_depth,
                )?;
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    skip_active_subtree(
                        reader,
                        limits,
                        base_depth
                            .checked_add(sub_depth)
                            .ok_or(OdfError::MalformedContent)?,
                        elements,
                        attributes,
                        attribute_bytes,
                        cancellation,
                    )?;
                    sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    buffer.clear();
                    continue;
                }
                if region_depth.is_none() && is_name(&name, NamespaceKind::Text, b"changed-region")
                {
                    region_depth = Some(sub_depth);
                    current_id = read_changed_region_id(
                        reader,
                        &element,
                        attributes,
                        attribute_bytes,
                        limits,
                    )?;
                    current_kind = None;
                    author.clear();
                    date.clear();
                    deleted.clear();
                } else if region_depth.is_some() && capture.is_none() {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    if is_name(&name, NamespaceKind::Text, b"insertion") {
                        current_kind = Some(RevisionKind::Insertion);
                    } else if is_name(&name, NamespaceKind::Text, b"deletion") {
                        current_kind = Some(RevisionKind::Deletion);
                    } else if is_name(&name, NamespaceKind::Dc, b"creator") {
                        capture = Some(CommentCapture::Author);
                        capture_depth = Some(sub_depth);
                    } else if is_name(&name, NamespaceKind::Dc, b"date") {
                        capture = Some(CommentCapture::Date);
                        capture_depth = Some(sub_depth);
                    } else if current_kind == Some(RevisionKind::Deletion)
                        && name.namespace == NamespaceKind::Text
                        && matches!(name.local.as_slice(), b"p" | b"h")
                    {
                        if !deleted.is_empty() {
                            push_bounded_text(&mut deleted, "\n", limits.max_text_bytes);
                        }
                        capture = Some(CommentCapture::Body);
                        capture_depth = Some(sub_depth);
                    }
                } else {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                }
            }
            Event::Empty(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                }
                if capture == Some(CommentCapture::Body) {
                    if is_name(&name, NamespaceKind::Text, b"s") {
                        let mut count = 1_usize;
                        for attribute in element.attributes() {
                            let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                            count_attribute(&attribute, attributes, attribute_bytes, limits)?;
                            let (namespace, local) =
                                reader.resolver().resolve_attribute(attribute.key);
                            if namespace_kind(&namespace) == NamespaceKind::Text
                                && local.as_ref() == b"c"
                            {
                                count = decode_attribute(&attribute)?
                                    .parse()
                                    .map_err(|_| OdfError::MalformedContent)?;
                                if count == 0 {
                                    return Err(OdfError::MalformedContent);
                                }
                            }
                        }
                        enforce("odf_content_space_repeat", count, limits.max_space_repeat)?;
                        push_bounded_text(&mut deleted, &" ".repeat(count), limits.max_text_bytes);
                    } else if is_name(&name, NamespaceKind::Text, b"tab")
                        || is_name(&name, NamespaceKind::Text, b"line-break")
                    {
                        count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                        let whitespace = if name.local.as_slice() == b"tab" {
                            "\t"
                        } else {
                            "\n"
                        };
                        push_bounded_text(&mut deleted, whitespace, limits.max_text_bytes);
                    } else {
                        count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    }
                } else {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                }
            }
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                if capture_depth == Some(sub_depth) {
                    capture = None;
                    capture_depth = None;
                }
                if region_depth == Some(sub_depth) {
                    if let (Some(id), Some(kind)) = (current_id.take(), current_kind.take()) {
                        regions.insert(
                            id,
                            RevisionMeta {
                                kind,
                                author: (!author.is_empty()).then(|| author.clone()),
                                date: (!date.is_empty()).then(|| date.clone()),
                                deleted: (!deleted.is_empty()).then(|| deleted.clone()),
                            },
                        );
                    }
                    region_depth = None;
                }
                sub_depth -= 1;
            }
            Event::Text(text) => {
                let Some(kind) = capture else {
                    buffer.clear();
                    continue;
                };
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                append_captured_text(
                    kind,
                    &value,
                    &mut author,
                    &mut date,
                    &mut deleted,
                    limits.max_text_bytes,
                    text_bytes,
                    limits,
                )?;
            }
            Event::GeneralRef(reference) if capture == Some(CommentCapture::Body) => {
                let value = decode_reference(&reference)?;
                append_captured_text(
                    CommentCapture::Body,
                    &value,
                    &mut author,
                    &mut date,
                    &mut deleted,
                    limits.max_text_bytes,
                    text_bytes,
                    limits,
                )?;
            }
            Event::CData(text) if capture == Some(CommentCapture::Body) => {
                let value = text.decode().map_err(|_| OdfError::MalformedContent)?;
                append_captured_text(
                    CommentCapture::Body,
                    &value,
                    &mut author,
                    &mut date,
                    &mut deleted,
                    limits.max_text_bytes,
                    text_bytes,
                    limits,
                )?;
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok(regions)
}

const MAX_CHANGE_ID_BYTES: usize = 4096;

fn read_changed_region_id(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<String>, OdfError> {
    let mut id = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"id" {
            id = Some(decode_attribute(&attribute)?);
        }
    }
    Ok(id.filter(|id| !id.is_empty() && id.len() <= MAX_CHANGE_ID_BYTES))
}

fn read_change_id(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<String>, OdfError> {
    let mut id = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"change-id" {
            id = Some(decode_attribute(&attribute)?);
        }
    }
    Ok(id.filter(|id| !id.is_empty() && id.len() <= MAX_CHANGE_ID_BYTES))
}

fn read_draw_control_id(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<String>, OdfError> {
    let mut id = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Draw && local.as_ref() == b"control" {
            id = Some(decode_attribute(&attribute)?);
        }
    }
    Ok(id.filter(|id| !id.is_empty() && id.len() <= MAX_CHANGE_ID_BYTES))
}

#[allow(clippy::too_many_arguments)]
fn parse_forms(
    reader: &mut NsReader<&[u8]>,
    element: &BytesStart<'_>,
    base_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<BTreeMap<String, FormControlDraft>, OdfError> {
    count_attributes_only(element, attributes, attribute_bytes, limits)?;
    let mut controls: BTreeMap<String, FormControlDraft> = BTreeMap::new();
    let mut open_listbox: Option<OpenListbox> = None;
    let mut sub_depth = 0_usize;
    let mut buffer = Vec::new();

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        let (element, is_start) = match &event {
            Event::Eof | Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => (Some(element), true),
            Event::Empty(element) => (Some(element), false),
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                if open_listbox
                    .as_ref()
                    .is_some_and(|lb| lb.depth == sub_depth)
                {
                    let lb = open_listbox.take().ok_or(OdfError::MalformedContent)?;
                    controls.entry(lb.id).or_insert(FormControlDraft {
                        name: lb.name,
                        kind: FormControlKind::DropDown {
                            entries: lb.entries,
                        },
                    });
                }
                sub_depth -= 1;
                buffer.clear();
                continue;
            }
            _ => {
                buffer.clear();
                continue;
            }
        };
        let Some(element) = element else {
            buffer.clear();
            continue;
        };
        if is_start {
            sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
            enforce(
                "odf_content_xml_depth",
                base_depth
                    .checked_add(sub_depth)
                    .ok_or(OdfError::MalformedContent)?,
                limits.max_xml_depth,
            )?;
        }
        *elements = checked_increment(*elements)?;
        enforce(
            "odf_content_xml_elements",
            *elements,
            limits.max_xml_elements,
        )?;
        validate_name(element, limits)?;
        let name = resolved_name(reader, element);
        if is_active(&name) {
            reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
            count_attributes_only(element, attributes, attribute_bytes, limits)?;
            if is_start {
                skip_active_subtree(
                    reader,
                    limits,
                    base_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    elements,
                    attributes,
                    attribute_bytes,
                    cancellation,
                )?;
                sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
            }
            buffer.clear();
            continue;
        }
        if let Some(listbox) = &mut open_listbox {
            if is_name(&name, NamespaceKind::Form, b"option") {
                if let Some(label) =
                    read_form_option_label(reader, element, attributes, attribute_bytes, limits)?
                    && listbox.entries.len() < 512
                {
                    listbox.entries.push(label);
                }
            } else {
                count_attributes_only(element, attributes, attribute_bytes, limits)?;
            }
            buffer.clear();
            continue;
        }
        if is_name(&name, NamespaceKind::Form, b"listbox")
            || is_name(&name, NamespaceKind::Form, b"combobox")
        {
            if let Some((id, form_name)) =
                read_form_id_name(reader, element, attributes, attribute_bytes, limits)?
            {
                if is_start {
                    open_listbox = Some(OpenListbox {
                        id,
                        name: form_name,
                        depth: sub_depth,
                        entries: Vec::new(),
                    });
                } else {
                    controls.entry(id).or_insert(FormControlDraft {
                        name: form_name,
                        kind: FormControlKind::DropDown {
                            entries: Vec::new(),
                        },
                    });
                }
            }
            buffer.clear();
            continue;
        }
        let control_kind = if is_name(&name, NamespaceKind::Form, b"text") {
            Some(FormControlKind::Text)
        } else if is_name(&name, NamespaceKind::Form, b"checkbox") {
            Some(FormControlKind::CheckBox { checked: None })
        } else {
            None
        };
        if let Some(kind) = control_kind {
            if let Some((id, control)) =
                read_form_control(reader, element, kind, attributes, attribute_bytes, limits)?
            {
                controls.entry(id).or_insert(control);
            }
        } else {
            count_attributes_only(element, attributes, attribute_bytes, limits)?;
            if name.namespace == NamespaceKind::Form
                && !is_name(&name, NamespaceKind::Form, b"form")
            {
                reporter.report(
                    "odf.form.unsupported-control".to_owned(),
                    ModelOutcome::Degraded,
                );
            }
        }
        buffer.clear();
    }
    Ok(controls)
}

fn read_form_control(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    kind: FormControlKind,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<(String, FormControlDraft)>, OdfError> {
    let mut id = None;
    let mut name = None;
    let mut checked = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Form {
            match local.as_ref() {
                b"id" => id = Some(decode_attribute(&attribute)?),
                b"name" => name = Some(decode_attribute(&attribute)?),
                b"current-state" => {
                    checked = match decode_attribute(&attribute)?.trim() {
                        "checked" => Some(true),
                        "unchecked" => Some(false),
                        _ => None,
                    }
                }
                _ => {}
            }
        }
    }
    let id = id.filter(|id| !id.is_empty() && id.len() <= MAX_CHANGE_ID_BYTES);
    let name = name.filter(|name| name.len() <= 255 && name.chars().all(is_xml_text_char));
    let kind = match kind {
        FormControlKind::CheckBox { .. } => FormControlKind::CheckBox { checked },
        other => other,
    };
    Ok(id.map(|id| (id, FormControlDraft { name, kind })))
}

fn read_form_id_name(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<(String, Option<String>)>, OdfError> {
    let mut id = None;
    let mut name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Form {
            match local.as_ref() {
                b"id" => id = Some(decode_attribute(&attribute)?),
                b"name" => name = Some(decode_attribute(&attribute)?),
                _ => {}
            }
        }
    }
    let id = id.filter(|id| !id.is_empty() && id.len() <= MAX_CHANGE_ID_BYTES);
    let name = name.filter(|name| name.len() <= 255 && name.chars().all(is_xml_text_char));
    Ok(id.map(|id| (id, name)))
}

fn read_form_option_label(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<String>, OdfError> {
    let mut label = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Form && local.as_ref() == b"label" {
            label = Some(decode_attribute(&attribute)?);
        }
    }
    Ok(label.filter(|label| label.len() <= 255 && label.chars().all(is_xml_text_char)))
}

fn read_href(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<String>, OdfError> {
    let mut href = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Xlink && local.as_ref() == b"href" {
            href = Some(decode_attribute(&attribute)?);
        }
    }
    Ok(href)
}

fn is_svg_title_or_desc(name: &ResolvedName) -> bool {
    name.namespace == NamespaceKind::Svg && matches!(name.local.as_slice(), b"title" | b"desc")
}

fn is_safe_media_href(href: &str) -> bool {
    !href.is_empty()
        && href.len() <= 255
        && !href.contains(':')
        && !href.contains('\\')
        && !href.starts_with('/')
        && !href.starts_with('#')
        && href != ".."
        && !href.starts_with("../")
        && !href.contains("/../")
        && !href.ends_with("/..")
        && !href.chars().any(|character| character.is_control())
}

fn media_type_from_href(href: &str) -> String {
    let extension = href
        .rsplit('.')
        .next()
        .filter(|extension| !extension.contains('/'))
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
    .to_owned()
}

fn parse_emu(value: &str) -> Option<i64> {
    let value = value.trim();
    let split = value
        .find(|character: char| character.is_ascii_alphabetic())
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number = number.trim().parse::<f64>().ok()?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    let emu = match unit.trim() {
        "cm" => number * 360_000.0,
        "mm" => number * 36_000.0,
        "in" => number * 914_400.0,
        "pt" => number * 12_700.0,
        "pc" => number * 152_400.0,
        _ => return None,
    };
    if !(0.0..=(MAX_EMU as f64)).contains(&emu) {
        return None;
    }
    Some(emu.round() as i64)
}

const MAX_TABLE_COLUMNS: usize = 16_384;

const MAX_COLUMN_WIDTH_TWIPS: i32 = 31_680;

#[allow(clippy::too_many_arguments)]
fn process_table_start(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut Vec<OpenTable>,
    table_count: &mut usize,
    leaf_depth: &mut Option<usize>,
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    match name.local.as_slice() {
        b"table" => start_table(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            table_count,
            automatic_styles,
            reporter,
        ),
        b"table-header-rows" | b"table-rows" => start_table_row_container(
            reader,
            element,
            name.local.as_slice() == b"table-header-rows",
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            reporter,
        ),
        b"table-column" => {
            add_table_columns(
                reader,
                element,
                depth,
                limits,
                attributes,
                attribute_bytes,
                open_tables,
                automatic_styles,
                reporter,
            )?;
            *leaf_depth = Some(depth);
            Ok(())
        }
        b"table-row" => start_table_row(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            automatic_styles,
            reporter,
        ),
        b"table-cell" => start_table_cell(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            automatic_styles,
            reporter,
        ),
        b"covered-table-cell" => {
            add_covered_table_cells(
                reader,
                element,
                depth,
                limits,
                attributes,
                attribute_bytes,
                open_tables,
                reporter,
            )?;
            *leaf_depth = Some(depth);
            Ok(())
        }
        _ => Err(OdfError::MalformedContent),
    }
}

#[allow(clippy::too_many_arguments)]
fn process_table_empty(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    table_row_count: &mut usize,
    table_cell_count: &mut usize,
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    match name.local.as_slice() {
        b"table-column" => add_table_columns(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            automatic_styles,
            reporter,
        ),
        b"covered-table-cell" => add_covered_table_cells(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            reporter,
        ),
        b"table-cell" => {
            start_table_cell(
                reader,
                element,
                depth,
                limits,
                attributes,
                attribute_bytes,
                open_tables,
                automatic_styles,
                reporter,
            )?;
            finish_table_cell(open_tables, limits)
        }
        b"table-header-rows" | b"table-rows" => {
            start_table_row_container(
                reader,
                element,
                name.local.as_slice() == b"table-header-rows",
                depth,
                limits,
                attributes,
                attribute_bytes,
                open_tables,
                reporter,
            )?;
            let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
            table.row_container_depth = None;
            table.row_container_header = false;
            Ok(())
        }
        b"table-row" => {
            start_table_row(
                reader,
                element,
                depth,
                limits,
                attributes,
                attribute_bytes,
                open_tables,
                automatic_styles,
                reporter,
            )?;
            finish_table_row(open_tables, limits, table_row_count, table_cell_count)
        }
        b"table" => Err(OdfError::MalformedContent),
        _ => Err(OdfError::MalformedContent),
    }
}

#[allow(clippy::too_many_arguments)]
fn start_table(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut Vec<OpenTable>,
    table_count: &mut usize,
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if let Some(parent) = open_tables.last()
        && parent
            .current_row
            .as_ref()
            .and_then(|row| row.current_cell.as_ref())
            .is_none()
    {
        return Err(OdfError::MalformedContent);
    }
    *table_count = checked_increment(*table_count)?;
    enforce("odf_content_tables", *table_count, limits.max_tables)?;
    let nesting = open_tables
        .len()
        .checked_add(1)
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_table_depth", nesting, limits.max_table_depth)?;
    let mut alignment = None;
    let mut width = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Table && local.as_ref() == b"style-name" {
            let style_name = decode_attribute(&attribute)?;
            match automatic_styles.get(&(StyleFamily::Table, style_name)) {
                Some(style) => {
                    alignment = style.table_alignment;
                    width = style.table_width;
                }
                None => {
                    reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
                }
            }
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    open_tables.push(OpenTable {
        depth,
        columns: 0,
        alignment,
        width,
        column_widths: Vec::new(),
        rows: Vec::new(),
        row_container_depth: None,
        row_container_header: false,
        current_row: None,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_table_row_container(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    header: bool,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
    if table.current_row.is_some()
        || table.row_container_depth.is_some()
        || depth != table.depth + 1
    {
        return Err(OdfError::MalformedContent);
    }
    count_and_report_attributes(
        reader,
        element,
        attributes,
        attribute_bytes,
        limits,
        reporter,
    )?;
    table.row_container_depth = Some(depth);
    table.row_container_header = header;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_table_columns(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
    if table.current_row.is_some()
        || table.row_container_depth.is_some()
        || depth != table.depth + 1
    {
        return Err(OdfError::MalformedContent);
    }
    let repeat = read_table_repeat(
        reader,
        element,
        b"number-columns-repeated",
        &[b"style-name"],
        limits,
        attributes,
        attribute_bytes,
        reporter,
    )?;
    let mut width = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Table && local.as_ref() == b"style-name" {
            let style_name = decode_attribute(&attribute)?;
            match automatic_styles.get(&(StyleFamily::TableColumn, style_name)) {
                Some(style) => width = style.column_width_twips,
                None => {
                    reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
                }
            }
        }
    }
    let observed = table
        .columns
        .checked_add(repeat)
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_table_columns", observed, MAX_TABLE_COLUMNS)?;
    table.columns = observed;
    table
        .column_widths
        .extend(std::iter::repeat_n(width, repeat));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_table_row(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
    let expected_depth = table.row_container_depth.unwrap_or(table.depth) + 1;
    if table.current_row.is_some() || depth != expected_depth {
        return Err(OdfError::MalformedContent);
    }
    let repeat = read_table_repeat(
        reader,
        element,
        b"number-rows-repeated",
        &[b"style-name"],
        limits,
        attributes,
        attribute_bytes,
        reporter,
    )?;
    let mut height = RowHeight::default();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Table && local.as_ref() == b"style-name" {
            let style_name = decode_attribute(&attribute)?;
            match automatic_styles.get(&(StyleFamily::TableRow, style_name)) {
                Some(style) => height = style.row_height,
                None => {
                    reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
                }
            }
        }
    }
    table.current_row = Some(OpenTableRow {
        depth,
        repeat,
        header: table.row_container_header,
        height,
        slots: Vec::new(),
        current_cell: None,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_table_cell(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let row = open_tables
        .last_mut()
        .and_then(|table| table.current_row.as_mut())
        .ok_or(OdfError::MalformedContent)?;
    if row.current_cell.is_some() || depth != row.depth + 1 {
        return Err(OdfError::MalformedContent);
    }
    let mut repeat = None;
    let mut column_span = None;
    let mut row_span = None;
    let mut shading_fill = None;
    let mut vertical_alignment = None;
    let mut borders = TableBorders::default();
    let mut margins = CellMargins::default();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Table {
            if local.as_ref() == b"style-name" {
                let style_name = decode_attribute(&attribute)?;
                match automatic_styles.get(&(StyleFamily::TableCell, style_name)) {
                    Some(style) => {
                        shading_fill = style.cell_shading_fill;
                        vertical_alignment = style.cell_vertical_alignment;
                        borders = style.cell_borders.clone();
                        margins = style.cell_margins;
                    }
                    None => {
                        reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
                    }
                }
                continue;
            }
            let target = match local.as_ref() {
                b"number-columns-repeated" => &mut repeat,
                b"number-columns-spanned" => &mut column_span,
                b"number-rows-spanned" => &mut row_span,
                _ => {
                    reporter.report(
                        attribute_feature(reader, &attribute),
                        ModelOutcome::Degraded,
                    );
                    continue;
                }
            };
            if target.is_some() {
                return Err(OdfError::MalformedContent);
            }
            *target = Some(parse_positive_usize(&decode_attribute(&attribute)?)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let repeat = repeat.unwrap_or(1);
    let column_span = column_span.unwrap_or(1);
    let row_span = row_span.unwrap_or(1);
    enforce("odf_content_table_columns", column_span, MAX_TABLE_COLUMNS)?;
    let column_span = u32::try_from(column_span).map_err(|_| OdfError::MalformedContent)?;
    let row_span = u32::try_from(row_span).map_err(|_| OdfError::MalformedContent)?;
    row.current_cell = Some(OpenTableCell {
        depth,
        repeat,
        column_span,
        row_span,
        shading_fill,
        vertical_alignment,
        borders,
        margins,
        blocks: Vec::new(),
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_covered_table_cells(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let row = open_tables
        .last_mut()
        .and_then(|table| table.current_row.as_mut())
        .ok_or(OdfError::MalformedContent)?;
    if row.current_cell.is_some() || depth != row.depth + 1 {
        return Err(OdfError::MalformedContent);
    }
    let repeat = read_table_repeat(
        reader,
        element,
        b"number-columns-repeated",
        &[],
        limits,
        attributes,
        attribute_bytes,
        reporter,
    )?;
    let observed = row
        .slots
        .len()
        .checked_add(repeat)
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_table_columns", observed, MAX_TABLE_COLUMNS)?;
    enforce("odf_content_table_cells", observed, limits.max_table_cells)?;
    row.slots
        .extend(std::iter::repeat_n(TableSlotDraft::Covered, repeat));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_table_repeat(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    expected_local: &[u8],
    recognized: &[&[u8]],
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<usize, OdfError> {
    let mut repeat = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Table && local.as_ref() == expected_local {
            if repeat.is_some() {
                return Err(OdfError::MalformedContent);
            }
            repeat = Some(parse_positive_usize(&decode_attribute(&attribute)?)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Table
            && recognized.contains(&local.as_ref())
        {
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(repeat.unwrap_or(1))
}

fn parse_positive_usize(raw: &str) -> Result<usize, OdfError> {
    let value = raw
        .parse::<usize>()
        .map_err(|_| OdfError::MalformedContent)?;
    if value == 0 {
        return Err(OdfError::MalformedContent);
    }
    Ok(value)
}

fn finish_table_cell(
    open_tables: &mut [OpenTable],
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    let row = open_tables
        .last_mut()
        .and_then(|table| table.current_row.as_mut())
        .ok_or(OdfError::MalformedContent)?;
    let cell = row.current_cell.take().ok_or(OdfError::MalformedContent)?;
    let observed = row
        .slots
        .len()
        .checked_add(cell.repeat)
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_table_columns", observed, MAX_TABLE_COLUMNS)?;
    enforce("odf_content_table_cells", observed, limits.max_table_cells)?;
    let draft = TableCellDraft {
        column_span: cell.column_span,
        row_span: cell.row_span,
        shading_fill: cell.shading_fill,
        vertical_alignment: cell.vertical_alignment,
        borders: cell.borders,
        margins: cell.margins,
        blocks: cell.blocks,
    };
    row.slots.extend(std::iter::repeat_n(
        TableSlotDraft::Cell(draft),
        cell.repeat,
    ));
    Ok(())
}

fn finish_table_row(
    open_tables: &mut [OpenTable],
    limits: OdfImportLimits,
    table_row_count: &mut usize,
    table_cell_count: &mut usize,
) -> Result<(), OdfError> {
    let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
    let row = table.current_row.take().ok_or(OdfError::MalformedContent)?;
    if row.current_cell.is_some() || row.slots.is_empty() {
        return Err(OdfError::MalformedContent);
    }
    let rows_observed = table_row_count
        .checked_add(row.repeat)
        .ok_or(OdfError::MalformedContent)?;
    enforce(
        "odf_content_table_rows",
        rows_observed,
        limits.max_table_rows,
    )?;
    let added_cells = row
        .slots
        .len()
        .checked_mul(row.repeat)
        .ok_or(OdfError::MalformedContent)?;
    let cells_observed = table_cell_count
        .checked_add(added_cells)
        .ok_or(OdfError::MalformedContent)?;
    enforce(
        "odf_content_table_cells",
        cells_observed,
        limits.max_table_cells,
    )?;
    *table_row_count = rows_observed;
    *table_cell_count = cells_observed;
    let draft = TableRowDraft {
        header: row.header,
        height: row.height,
        slots: row.slots,
    };
    table.rows.extend(std::iter::repeat_n(draft, row.repeat));
    Ok(())
}

fn finish_table(
    open_tables: &mut Vec<OpenTable>,
    blocks: &mut Vec<BlockDraft>,
    open_note: &mut Option<OpenNote>,
) -> Result<(), OdfError> {
    let table = open_tables.pop().ok_or(OdfError::MalformedContent)?;
    if table.current_row.is_some() || table.row_container_depth.is_some() || table.rows.is_empty() {
        return Err(OdfError::MalformedContent);
    }
    let columns = table
        .rows
        .iter()
        .map(|row| row.slots.len())
        .max()
        .unwrap_or(0)
        .max(table.columns);
    enforce("odf_content_table_columns", columns, MAX_TABLE_COLUMNS)?;
    let draft = TableDraft {
        columns,
        column_widths: table.column_widths,
        alignment: table.alignment,
        width: table.width,
        rows: table.rows,
    };
    validate_table_topology(&draft)?;
    push_block_draft(blocks, open_tables, open_note, BlockDraft::Table(draft))
}

fn validate_table_topology(table: &TableDraft) -> Result<(), OdfError> {
    let mut occupied = BTreeMap::<(usize, usize), (usize, usize)>::new();
    for (row_index, row) in table.rows.iter().enumerate() {
        for (column_index, slot) in row.slots.iter().enumerate() {
            let TableSlotDraft::Cell(cell) = slot else {
                continue;
            };
            if occupied.contains_key(&(row_index, column_index)) {
                return Err(OdfError::MalformedContent);
            }
            let row_end = row_index
                .checked_add(cell.row_span as usize)
                .ok_or(OdfError::MalformedContent)?;
            let column_end = column_index
                .checked_add(cell.column_span as usize)
                .ok_or(OdfError::MalformedContent)?;
            if row_end > table.rows.len() || column_end > table.columns {
                return Err(OdfError::MalformedContent);
            }
            for covered_row in row_index..row_end {
                let target_row = table
                    .rows
                    .get(covered_row)
                    .ok_or(OdfError::MalformedContent)?;
                if column_end > target_row.slots.len() {
                    return Err(OdfError::MalformedContent);
                }
                for covered_column in column_index..column_end {
                    let coordinate = (covered_row, covered_column);
                    if occupied
                        .insert(coordinate, (row_index, column_index))
                        .is_some()
                    {
                        return Err(OdfError::MalformedContent);
                    }
                    if coordinate != (row_index, column_index)
                        && !matches!(
                            target_row.slots.get(covered_column),
                            Some(TableSlotDraft::Covered)
                        )
                    {
                        return Err(OdfError::MalformedContent);
                    }
                }
            }
        }
    }
    for (row_index, row) in table.rows.iter().enumerate() {
        for (column_index, slot) in row.slots.iter().enumerate() {
            if matches!(slot, TableSlotDraft::Covered)
                && !occupied.contains_key(&(row_index, column_index))
            {
                return Err(OdfError::MalformedContent);
            }
        }
    }
    Ok(())
}

fn push_block_draft(
    blocks: &mut Vec<BlockDraft>,
    open_tables: &mut [OpenTable],
    open_note: &mut Option<OpenNote>,
    block: BlockDraft,
) -> Result<(), OdfError> {
    if open_note
        .as_ref()
        .is_some_and(|note| open_tables.len() <= note.table_stack_len)
    {
        open_note
            .as_mut()
            .ok_or(OdfError::MalformedContent)?
            .blocks
            .push(block);
    } else if let Some(table) = open_tables.last_mut() {
        let cell = table
            .current_row
            .as_mut()
            .and_then(|row| row.current_cell.as_mut())
            .ok_or(OdfError::MalformedContent)?;
        cell.blocks.push(block);
    } else {
        blocks.push(block);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_note(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    active_run_properties: &mut RunProperties,
    open_spans: &mut Vec<OpenSpan>,
    open_lists: &mut Vec<OpenList>,
    open_list_items: &mut Vec<OpenListItem>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    open_tables: &[OpenTable],
    notes: &[NoteDraft],
    note_source_ids: &mut BTreeSet<String>,
    open_note: &mut Option<OpenNote>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if open_note.is_some() {
        return Err(OdfError::MalformedContent);
    }
    enforce(
        "odf_content_notes",
        notes
            .len()
            .checked_add(1)
            .ok_or(OdfError::MalformedContent)?,
        limits.max_notes,
    )?;
    let mut source_id = None;
    let mut kind = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"id" {
            if source_id.is_some() {
                return Err(OdfError::MalformedContent);
            }
            source_id = Some(decode_attribute(&attribute)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Text
            && local.as_ref() == b"note-class"
        {
            if kind.is_some() {
                return Err(OdfError::MalformedContent);
            }
            kind = Some(match decode_attribute(&attribute)?.as_str() {
                "footnote" => NoteKind::Footnote,
                "endnote" => NoteKind::Endnote,
                _ => return Err(OdfError::MalformedContent),
            });
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let source_id = source_id.ok_or(OdfError::MalformedContent)?;
    if source_id.is_empty() || source_id.len() > 255 || !note_source_ids.insert(source_id.clone()) {
        return Err(OdfError::MalformedContent);
    }
    let outer = SuspendedInlineContext {
        paragraph: current.take().ok_or(OdfError::MalformedContent)?,
        active_link: active_link.take(),
        active_run_properties: std::mem::take(active_run_properties),
        open_spans: std::mem::take(open_spans),
        open_lists: std::mem::take(open_lists),
        open_list_items: std::mem::take(open_list_items),
        open_bookmarks: std::mem::take(open_bookmarks),
    };
    *open_note = Some(OpenNote {
        depth,
        body_depth: None,
        body_seen: false,
        citation_depth: None,
        citation_has_text: false,
        kind: kind.ok_or(OdfError::MalformedContent)?,
        blocks: Vec::new(),
        table_stack_len: open_tables.len(),
        outer,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_note_container_start(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_note: &mut Option<OpenNote>,
    empty: bool,
    reporter: &mut Reporter,
) -> Result<bool, OdfError> {
    let note = open_note.as_mut().ok_or(OdfError::MalformedContent)?;
    if depth != note.depth + 1 {
        return Ok(false);
    }
    if is_name(name, NamespaceKind::Text, b"note-citation") {
        if note.citation_depth.is_some() || note.body_seen {
            return Err(OdfError::MalformedContent);
        }
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        if !empty {
            note.citation_depth = Some(depth);
        }
        return Ok(true);
    }
    if is_name(name, NamespaceKind::Text, b"note-body") {
        if note.body_seen || note.citation_depth.is_some() {
            return Err(OdfError::MalformedContent);
        }
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        note.body_seen = true;
        if !empty {
            note.body_depth = Some(depth);
        }
        return Ok(true);
    }
    Err(OdfError::MalformedContent)
}

#[allow(clippy::too_many_arguments)]
fn finish_note(
    limits: OdfImportLimits,
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    active_run_properties: &mut RunProperties,
    open_spans: &mut Vec<OpenSpan>,
    open_lists: &mut Vec<OpenList>,
    open_list_items: &mut Vec<OpenListItem>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    open_tables: &[OpenTable],
    inline_nodes: &mut usize,
    notes: &mut Vec<NoteDraft>,
    open_note: &mut Option<OpenNote>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let note = open_note.take().ok_or(OdfError::MalformedContent)?;
    if !note.body_seen
        || note.body_depth.is_some()
        || note.citation_depth.is_some()
        || current.is_some()
        || active_link.is_some()
        || !open_spans.is_empty()
        || !open_lists.is_empty()
        || !open_list_items.is_empty()
        || !open_bookmarks.is_empty()
        || open_tables.len() != note.table_stack_len
    {
        return Err(OdfError::MalformedContent);
    }
    if note.citation_has_text {
        reporter.report(
            "odf.element.text.note-citation".to_owned(),
            ModelOutcome::Degraded,
        );
    }
    let index = notes.len();
    let kind = note.kind;
    notes.push(NoteDraft {
        kind,
        blocks: note.blocks,
    });
    *current = Some(note.outer.paragraph);
    *active_link = note.outer.active_link;
    *active_run_properties = note.outer.active_run_properties;
    *open_spans = note.outer.open_spans;
    *open_lists = note.outer.open_lists;
    *open_list_items = note.outer.open_list_items;
    *open_bookmarks = note.outer.open_bookmarks;
    *inline_nodes = checked_increment(*inline_nodes)?;
    enforce(
        "odf_content_inline_nodes",
        *inline_nodes,
        limits.max_inline_nodes,
    )?;
    push_inline_draft(
        current.as_mut().ok_or(OdfError::MalformedContent)?,
        active_link,
        InlineDraft::NoteReference { index, kind },
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_start(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    body_seen: &mut bool,
    body_depth: &mut Option<usize>,
    text_body_depth: &mut Option<usize>,
    leaf_depth: &mut Option<usize>,
    body_kind_seen: &mut bool,
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    bookmarks: &mut Vec<BookmarkDraft>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    inline_nodes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    open_lists: &[OpenList],
    open_list_items: &mut [OpenListItem],
    active_run_properties: &mut RunProperties,
    open_spans: &mut Vec<OpenSpan>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if is_name(name, NamespaceKind::Office, b"body") {
        if *body_seen || body_depth.is_some() || depth != 2 {
            return Err(OdfError::MalformedContent);
        }
        *body_seen = true;
        *body_depth = Some(depth);
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
    } else if body_depth.is_some() && depth == body_depth.unwrap_or(0) + 1 {
        if is_name(name, NamespaceKind::Office, b"text") {
            if *body_kind_seen {
                return Err(OdfError::MalformedContent);
            }
            *body_kind_seen = true;
            *text_body_depth = Some(depth);
            count_and_report_attributes(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?;
        } else if is_office_body_kind(name) {
            return Err(OdfError::UnsupportedDocumentKind);
        } else {
            return Err(OdfError::MalformedContent);
        }
    } else if text_body_depth.is_some() && is_name(name, NamespaceKind::Text, b"p") {
        let numbering = list_numbering(depth, open_lists, open_list_items)?;
        start_paragraph(
            reader,
            element,
            depth,
            false,
            limits,
            attributes,
            attribute_bytes,
            current,
            automatic_styles,
            numbering,
            reporter,
        )?;
    } else if text_body_depth.is_some() && is_name(name, NamespaceKind::Text, b"h") {
        let numbering = list_numbering(depth, open_lists, open_list_items)?;
        start_paragraph(
            reader,
            element,
            depth,
            true,
            limits,
            attributes,
            attribute_bytes,
            current,
            automatic_styles,
            numbering,
            reporter,
        )?;
    } else if current.is_some() {
        let is_leaf = is_name(name, NamespaceKind::Text, b"s")
            || is_name(name, NamespaceKind::Text, b"tab")
            || is_name(name, NamespaceKind::Text, b"line-break")
            || is_bookmark_element(name);
        process_inline(
            reader,
            element,
            name,
            limits,
            attributes,
            attribute_bytes,
            current,
            active_link,
            bookmarks,
            open_bookmarks,
            depth,
            inline_nodes,
            text_bytes,
            automatic_styles,
            active_run_properties,
            open_spans,
            reporter,
        )?;
        if is_leaf {
            *leaf_depth = Some(depth);
        }
    } else {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        if text_body_depth.is_some() {
            reporter.report(feature("element", name), ModelOutcome::Degraded);
        } else if depth == 2 {
            reporter.report(feature("element", name), ModelOutcome::Omitted);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_empty(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    body_seen: &mut bool,
    body_depth: Option<usize>,
    text_body_depth: Option<usize>,
    body_kind_seen: &mut bool,
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    bookmarks: &mut Vec<BookmarkDraft>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    paragraphs: &mut Vec<ParagraphDraft>,
    blocks: &mut Vec<BlockDraft>,
    open_tables: &mut [OpenTable],
    open_note: &mut Option<OpenNote>,
    inline_nodes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    open_lists: &[OpenList],
    open_list_items: &mut [OpenListItem],
    active_run_properties: &mut RunProperties,
    open_spans: &mut Vec<OpenSpan>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if is_name(name, NamespaceKind::Office, b"body") && depth == 2 {
        if *body_seen {
            return Err(OdfError::MalformedContent);
        }
        *body_seen = true;
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
    } else if is_name(name, NamespaceKind::Office, b"text") && body_depth == Some(2) && depth == 3 {
        if *body_kind_seen {
            return Err(OdfError::MalformedContent);
        }
        *body_kind_seen = true;
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
    } else if text_body_depth.is_some()
        && (is_name(name, NamespaceKind::Text, b"p") || is_name(name, NamespaceKind::Text, b"h"))
    {
        let numbering = list_numbering(depth, open_lists, open_list_items)?;
        start_paragraph(
            reader,
            element,
            depth,
            is_name(name, NamespaceKind::Text, b"h"),
            limits,
            attributes,
            attribute_bytes,
            current,
            automatic_styles,
            numbering,
            reporter,
        )?;
        push_paragraph_block(
            paragraphs,
            blocks,
            open_tables,
            open_note,
            current.take().ok_or(OdfError::MalformedContent)?,
            limits,
        )?;
    } else if current.is_some() {
        process_inline(
            reader,
            element,
            name,
            limits,
            attributes,
            attribute_bytes,
            current,
            active_link,
            bookmarks,
            open_bookmarks,
            depth,
            inline_nodes,
            text_bytes,
            automatic_styles,
            active_run_properties,
            open_spans,
            reporter,
        )?;
        if is_name(name, NamespaceKind::Text, b"a") {
            finish_link(current, active_link, reporter)?;
        } else if is_name(name, NamespaceKind::Text, b"span") {
            let span = open_spans.pop().ok_or(OdfError::MalformedContent)?;
            if span.depth != depth {
                return Err(OdfError::MalformedContent);
            }
            *active_run_properties = span.previous_properties;
            if let Some(paragraph) = current.as_mut() {
                paragraph.style_ref = span.previous_style_ref;
            }
        }
    } else {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        if text_body_depth.is_some() {
            reporter.report(feature("element", name), ModelOutcome::Degraded);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_paragraph(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    heading: bool,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    current: &mut Option<ParagraphDraft>,
    automatic_styles: &AutomaticStyles,
    numbering: Option<ListParagraphDraft>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if current.is_some() {
        return Err(OdfError::MalformedContent);
    }
    let mut outline_level = None;
    let mut alignment = None;
    let mut paragraph_properties = ParagraphProperties::default();
    let mut paragraph_style_ref = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if heading
            && namespace_kind(&namespace) == NamespaceKind::Text
            && local.as_ref() == b"outline-level"
        {
            let raw = decode_attribute(&attribute)?;
            let parsed = raw.parse::<u16>().map_err(|_| OdfError::MalformedContent)?;
            if parsed == 0 {
                return Err(OdfError::MalformedContent);
            }
            outline_level = Some(
                u8::try_from(parsed.saturating_sub(1).min(9))
                    .map_err(|_| OdfError::MalformedContent)?,
            );
            if parsed > 10 {
                reporter.report(
                    "odf.attribute.text.outline-level".to_owned(),
                    ModelOutcome::Degraded,
                );
            }
        } else if namespace_kind(&namespace) == NamespaceKind::Text
            && local.as_ref() == b"style-name"
        {
            let style_name = decode_attribute(&attribute)?;
            if let Some(style) = automatic_styles.get(&(StyleFamily::Paragraph, style_name.clone()))
            {
                if style.named {
                    paragraph_style_ref = Some(style_name);
                } else {
                    alignment = style.alignment;
                    paragraph_properties = style.paragraph_properties.clone();
                }
            } else {
                reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
            }
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    if heading && outline_level.is_none() {
        return Err(OdfError::MalformedContent);
    }
    *current = Some(ParagraphDraft {
        depth,
        outline_level,
        alignment,
        paragraph_properties,
        numbering,
        inlines: Vec::new(),
        merge_barrier: false,
        style_ref: None,
        paragraph_style_ref,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_inline(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    bookmarks: &mut Vec<BookmarkDraft>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    depth: usize,
    inline_nodes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    active_run_properties: &mut RunProperties,
    open_spans: &mut Vec<OpenSpan>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if is_name(name, NamespaceKind::Text, b"s") {
        let mut count = 1_usize;
        for attribute in element.attributes() {
            let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
            count_attribute(&attribute, attributes, attribute_bytes, limits)?;
            let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
            if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"c" {
                count = decode_attribute(&attribute)?
                    .parse()
                    .map_err(|_| OdfError::MalformedContent)?;
                if count == 0 {
                    return Err(OdfError::MalformedContent);
                }
            } else if !is_namespace_declaration(&attribute) {
                reporter.report(
                    attribute_feature(reader, &attribute),
                    ModelOutcome::Degraded,
                );
            }
        }
        enforce("odf_content_space_repeat", count, limits.max_space_repeat)?;
        let spaces = " ".repeat(count);
        append_text(
            current.as_mut().ok_or(OdfError::MalformedContent)?,
            active_link,
            &spaces,
            active_run_properties,
            text_bytes,
            limits,
        )?;
    } else if is_name(name, NamespaceKind::Text, b"tab")
        || is_name(name, NamespaceKind::Text, b"line-break")
    {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        *inline_nodes = checked_increment(*inline_nodes)?;
        enforce(
            "odf_content_inline_nodes",
            *inline_nodes,
            limits.max_inline_nodes,
        )?;
        push_inline_draft(
            current.as_mut().ok_or(OdfError::MalformedContent)?,
            active_link,
            if is_name(name, NamespaceKind::Text, b"tab") {
                InlineDraft::Tab
            } else {
                InlineDraft::LineBreak
            },
        );
    } else if is_name(name, NamespaceKind::Text, b"a") {
        if active_link.is_some() {
            return Err(OdfError::MalformedContent);
        }
        *active_link = Some(LinkDraft {
            depth,
            target: read_link_target(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?,
            inlines: Vec::new(),
        });
    } else if is_bookmark_element(name) {
        let name_value = read_bookmark_name(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        process_bookmark(
            name,
            name_value,
            current.as_mut().ok_or(OdfError::MalformedContent)?,
            active_link,
            bookmarks,
            open_bookmarks,
            reporter,
        )?;
    } else if is_name(name, NamespaceKind::Text, b"span") {
        let (properties, named_ref) = read_span_properties(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            automatic_styles,
            reporter,
        )?;
        let previous_properties = active_run_properties.clone();
        merge_run_properties(active_run_properties, &properties);
        let paragraph = current.as_mut().ok_or(OdfError::MalformedContent)?;
        let previous_style_ref = paragraph.style_ref.take();
        paragraph.style_ref = named_ref;
        open_spans.push(OpenSpan {
            depth,
            previous_properties,
            previous_style_ref,
        });
    } else {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(feature("element", name), ModelOutcome::Degraded);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_span_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(RunProperties, Option<String>), OdfError> {
    let mut properties = RunProperties::default();
    let mut style_name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"style-name" {
            if style_name.is_some() {
                return Err(OdfError::MalformedContent);
            }
            style_name = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let mut named_ref = None;
    if let Some(style_name) = style_name {
        if let Some(style) = automatic_styles.get(&(StyleFamily::Text, style_name.clone())) {
            if style.named {
                named_ref = Some(style_name);
            } else {
                properties = style.run_properties.clone();
            }
        } else {
            reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
        }
    }
    Ok((properties, named_ref))
}

fn merge_run_properties(target: &mut RunProperties, overlay: &RunProperties) {
    if overlay.bold.is_some() {
        target.bold = overlay.bold;
    }
    if overlay.italic.is_some() {
        target.italic = overlay.italic;
    }
    if overlay.underline.is_some() {
        target.underline = overlay.underline;
    }
    if overlay.strike.is_some() {
        target.strike = overlay.strike;
    }
    if overlay.color.is_some() {
        target.color = overlay.color;
    }
    if overlay.size_half_points.is_some() {
        target.size_half_points = overlay.size_half_points;
    }
    if overlay.font_ref.is_some() {
        target.font_ref = overlay.font_ref.clone();
    }
    if overlay.vertical_alignment.is_some() {
        target.vertical_alignment = overlay.vertical_alignment;
    }
    if overlay.all_caps.is_some() {
        target.all_caps = overlay.all_caps;
    }
    if overlay.small_caps.is_some() {
        target.small_caps = overlay.small_caps;
    }
}

fn merge_paragraph_properties(target: &mut ParagraphProperties, overlay: &ParagraphProperties) {
    if let Some(overlay_indent) = &overlay.indentation {
        let indent = target.indentation.get_or_insert_with(Default::default);
        if overlay_indent.start_twips.is_some() {
            indent.start_twips = overlay_indent.start_twips;
        }
        if overlay_indent.end_twips.is_some() {
            indent.end_twips = overlay_indent.end_twips;
        }
        if overlay_indent.first_line_twips.is_some() || overlay_indent.hanging_twips.is_some() {
            indent.first_line_twips = overlay_indent.first_line_twips;
            indent.hanging_twips = overlay_indent.hanging_twips;
        }
    }
    if let Some(overlay_spacing) = &overlay.spacing {
        let spacing = target.spacing.get_or_insert_with(Default::default);
        if overlay_spacing.before_twips.is_some() {
            spacing.before_twips = overlay_spacing.before_twips;
        }
        if overlay_spacing.after_twips.is_some() {
            spacing.after_twips = overlay_spacing.after_twips;
        }
        if overlay_spacing.line_percent.is_some() {
            spacing.line_percent = overlay_spacing.line_percent;
        }
    }
    if overlay.keep_next.is_some() {
        target.keep_next = overlay.keep_next;
    }
    if overlay.keep_lines.is_some() {
        target.keep_lines = overlay.keep_lines;
    }
    if overlay.page_break_before.is_some() {
        target.page_break_before = overlay.page_break_before;
    }
}

fn keep_flag(value: &str, on: &str) -> Option<bool> {
    match value.trim() {
        token if token == on => Some(true),
        "auto" | "none" => Some(false),
        _ => None,
    }
}

fn append_text(
    paragraph: &mut ParagraphDraft,
    active_link: &mut Option<LinkDraft>,
    value: &str,
    properties: &RunProperties,
    text_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    *text_bytes = text_bytes
        .checked_add(value.len())
        .ok_or(OdfError::LimitExceeded {
            limit: "odf_content_text_bytes",
            observed: usize::MAX,
            allowed: limits.max_text_bytes,
        })?;
    enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
    if let Some(link) = active_link {
        push_text_draft(&mut link.inlines, value, properties, None);
    } else {
        paragraph.push_text(value, properties);
    }
    Ok(())
}

fn push_inline_draft(
    paragraph: &mut ParagraphDraft,
    active_link: &mut Option<LinkDraft>,
    inline: InlineDraft,
) {
    if let Some(link) = active_link {
        link.inlines.push(inline);
    } else {
        paragraph.inlines.push(inline);
    }
}

fn finish_link(
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let link = active_link.take().ok_or(OdfError::MalformedContent)?;
    let paragraph = current.as_mut().ok_or(OdfError::MalformedContent)?;
    if let Some(target) = link.target
        && !link.inlines.is_empty()
    {
        paragraph.inlines.push(InlineDraft::Hyperlink {
            target,
            inlines: link.inlines,
        });
    } else {
        if link.inlines.is_empty() {
            reporter.report("odf.element.text.a".to_owned(), ModelOutcome::Omitted);
        }
        for inline in link.inlines {
            match inline {
                InlineDraft::Text {
                    text, properties, ..
                } => {
                    paragraph.push_text(&text, properties.as_ref());
                }
                inline => paragraph.inlines.push(inline),
            }
        }
    }
    Ok(())
}

fn read_link_target(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<Option<HyperlinkTarget>, OdfError> {
    let mut href = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Xlink && local.as_ref() == b"href" {
            if href.is_some() {
                return Err(OdfError::MalformedContent);
            }
            href = Some(decode_attribute(&attribute)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Xlink
            && local.as_ref() == b"type"
            && decode_attribute(&attribute)? == "simple"
        {
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let Some(href) = href else {
        reporter.report("odf.element.text.a".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    };
    let blocked_scheme = has_blocked_link_scheme(&href);
    let target = if let Some(anchor) = href.strip_prefix('#') {
        if anchor.is_empty() || anchor.len() > 255 {
            None
        } else {
            Some(HyperlinkTarget::Internal(InternalTarget {
                anchor: anchor.to_owned(),
            }))
        }
    } else if href.is_empty() || href.len() > 2_048 || blocked_scheme {
        if blocked_scheme {
            reporter.report_with_retention(
                "odf.hyperlink.blocked-scheme".to_owned(),
                ModelOutcome::Degraded,
                RetentionOutcome::Blocked,
            );
        }
        None
    } else {
        Some(HyperlinkTarget::External(ExternalTarget {
            url: href,
            anchor: None,
        }))
    };
    if target.is_none() {
        reporter.report("odf.element.text.a".to_owned(), ModelOutcome::Degraded);
    }
    Ok(target)
}

pub(crate) fn has_blocked_link_scheme(href: &str) -> bool {
    let Some((scheme, _)) = href.split_once(':') else {
        return false;
    };
    !matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "mailto"
    )
}

fn read_toc_name(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<Option<String>, OdfError> {
    let mut name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"name" {
            name = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(name
        .filter(|name| !name.is_empty() && name.len() <= 255 && name.chars().all(is_xml_text_char)))
}

fn is_bookmark_element(name: &ResolvedName) -> bool {
    name.namespace == NamespaceKind::Text
        && matches!(
            name.local.as_slice(),
            b"bookmark" | b"bookmark-start" | b"bookmark-end"
        )
}

fn read_bookmark_name(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<Option<String>, OdfError> {
    let mut name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"name" {
            if name.is_some() {
                return Err(OdfError::MalformedContent);
            }
            name = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    if name
        .as_ref()
        .is_none_or(|name| name.is_empty() || name.len() > 255)
    {
        reporter.report("odf.attribute.text.name".to_owned(), ModelOutcome::Omitted);
        Ok(None)
    } else {
        Ok(name)
    }
}

fn process_bookmark(
    element_name: &ResolvedName,
    name: Option<String>,
    paragraph: &mut ParagraphDraft,
    active_link: &mut Option<LinkDraft>,
    bookmarks: &mut Vec<BookmarkDraft>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let Some(name) = name else {
        return Ok(());
    };
    if element_name.local == b"bookmark" {
        let index = bookmarks.len();
        bookmarks.push(BookmarkDraft { name, paired: true });
        push_inline_draft(paragraph, active_link, InlineDraft::BookmarkStart(index));
        push_inline_draft(paragraph, active_link, InlineDraft::BookmarkEnd(index));
    } else if element_name.local == b"bookmark-start" {
        if open_bookmarks.contains_key(&name) {
            return Err(OdfError::MalformedContent);
        }
        let index = bookmarks.len();
        bookmarks.push(BookmarkDraft {
            name: name.clone(),
            paired: false,
        });
        open_bookmarks.insert(name, index);
        push_inline_draft(paragraph, active_link, InlineDraft::BookmarkStart(index));
    } else {
        let Some(index) = open_bookmarks.remove(&name) else {
            reporter.report(
                "odf.element.text.bookmark-end".to_owned(),
                ModelOutcome::Omitted,
            );
            return Ok(());
        };
        bookmarks[index].paired = true;
        push_inline_draft(paragraph, active_link, InlineDraft::BookmarkEnd(index));
    }
    Ok(())
}

fn count_inline_drafts(inlines: &[InlineDraft], mut total: usize) -> Result<usize, OdfError> {
    for inline in inlines {
        total = total.checked_add(1).ok_or(OdfError::LimitExceeded {
            limit: "odf_content_inline_nodes",
            observed: usize::MAX,
            allowed: usize::MAX,
        })?;
        if let InlineDraft::Hyperlink { inlines, .. } = inline {
            total = count_inline_drafts(inlines, total)?;
        }
    }
    Ok(total)
}

#[derive(Default)]
struct ExpandedBlockCounts {
    paragraphs: usize,
    inline_nodes: usize,
    text_bytes: usize,
    tables: usize,
    table_rows: usize,
    table_cells: usize,
}

fn enforce_expanded_block_limits(
    blocks: &[BlockDraft],
    notes: &[NoteDraft],
    paragraphs: &[ParagraphDraft],
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    let mut counts = ExpandedBlockCounts::default();
    count_expanded_blocks(blocks, paragraphs, limits, &mut counts)?;
    enforce("odf_content_notes", notes.len(), limits.max_notes)?;
    for note in notes {
        count_expanded_blocks(&note.blocks, paragraphs, limits, &mut counts)?;
    }
    Ok(())
}

fn count_expanded_blocks(
    blocks: &[BlockDraft],
    paragraphs: &[ParagraphDraft],
    limits: OdfImportLimits,
    counts: &mut ExpandedBlockCounts,
) -> Result<(), OdfError> {
    for block in blocks {
        match block {
            BlockDraft::Paragraph(index) => {
                let paragraph = paragraphs.get(*index).ok_or(OdfError::InvalidModel)?;
                count_expanded_paragraph(paragraph, limits, counts)?;
            }
            BlockDraft::Table(table) => {
                counts.tables = checked_increment(counts.tables)?;
                enforce("odf_content_tables", counts.tables, limits.max_tables)?;
                let owners = table_owners(table)?;
                for (row_index, row) in table.rows.iter().enumerate() {
                    counts.table_rows = checked_increment(counts.table_rows)?;
                    enforce(
                        "odf_content_table_rows",
                        counts.table_rows,
                        limits.max_table_rows,
                    )?;
                    for (column_index, slot) in row.slots.iter().enumerate() {
                        counts.table_cells = checked_increment(counts.table_cells)?;
                        enforce(
                            "odf_content_table_cells",
                            counts.table_cells,
                            limits.max_table_cells,
                        )?;
                        match slot {
                            TableSlotDraft::Cell(cell) => {
                                if cell.blocks.is_empty() {
                                    count_empty_paragraph(limits, counts)?;
                                } else {
                                    count_expanded_blocks(
                                        &cell.blocks,
                                        paragraphs,
                                        limits,
                                        counts,
                                    )?;
                                }
                            }
                            TableSlotDraft::Covered => {
                                let (anchor_row, anchor_column) = owners
                                    .get(&(row_index, column_index))
                                    .copied()
                                    .ok_or(OdfError::InvalidModel)?;
                                if row_index > anchor_row && column_index == anchor_column {
                                    count_empty_paragraph(limits, counts)?;
                                }
                            }
                        }
                    }
                }
            }
            BlockDraft::Toc(toc) => {
                count_expanded_blocks(&toc.blocks, paragraphs, limits, counts)?;
            }
        }
    }
    Ok(())
}

fn count_expanded_paragraph(
    paragraph: &ParagraphDraft,
    limits: OdfImportLimits,
    counts: &mut ExpandedBlockCounts,
) -> Result<(), OdfError> {
    count_empty_paragraph(limits, counts)?;
    counts.inline_nodes = count_inline_drafts(&paragraph.inlines, counts.inline_nodes)?;
    enforce(
        "odf_content_inline_nodes",
        counts.inline_nodes,
        limits.max_inline_nodes,
    )?;
    let added_text = inline_draft_text_bytes(&paragraph.inlines)?;
    counts.text_bytes = counts
        .text_bytes
        .checked_add(added_text)
        .ok_or(OdfError::MalformedContent)?;
    enforce(
        "odf_content_text_bytes",
        counts.text_bytes,
        limits.max_text_bytes,
    )
}

fn count_empty_paragraph(
    limits: OdfImportLimits,
    counts: &mut ExpandedBlockCounts,
) -> Result<(), OdfError> {
    counts.paragraphs = checked_increment(counts.paragraphs)?;
    enforce(
        "odf_content_paragraphs",
        counts.paragraphs,
        limits.max_paragraphs,
    )
}

fn inline_draft_text_bytes(inlines: &[InlineDraft]) -> Result<usize, OdfError> {
    let mut total = 0_usize;
    for inline in inlines {
        match inline {
            InlineDraft::Text { text, .. } | InlineDraft::TextBox { body: text, .. } => {
                total = total
                    .checked_add(text.len())
                    .ok_or(OdfError::MalformedContent)?;
            }
            InlineDraft::Hyperlink { inlines, .. } | InlineDraft::Revision { inlines, .. } => {
                total = total
                    .checked_add(inline_draft_text_bytes(inlines)?)
                    .ok_or(OdfError::MalformedContent)?;
            }
            InlineDraft::Tab
            | InlineDraft::LineBreak
            | InlineDraft::BookmarkStart(_)
            | InlineDraft::BookmarkEnd(_)
            | InlineDraft::NoteReference { .. }
            | InlineDraft::Drawing(_)
            | InlineDraft::AnchoredDrawing(_)
            | InlineDraft::Shape(_)
            | InlineDraft::Group(_)
            | InlineDraft::Field(_)
            | InlineDraft::CommentReference(_)
            | InlineDraft::FormField(_) => {}
        }
    }
    Ok(total)
}

fn normalize_inline_drafts(
    inlines: &mut Vec<InlineDraft>,
    bookmarks: &[BookmarkDraft],
    reporter: &mut Reporter,
) {
    let mut normalized = Vec::with_capacity(inlines.len());
    for mut inline in std::mem::take(inlines) {
        if let InlineDraft::Hyperlink {
            inlines: children, ..
        } = &mut inline
        {
            normalize_inline_drafts(children, bookmarks, reporter);
            if children.is_empty() {
                reporter.report("odf.element.text.a".to_owned(), ModelOutcome::Omitted);
                continue;
            }
        }
        if let InlineDraft::Revision {
            inlines: children, ..
        } = &mut inline
        {
            normalize_inline_drafts(children, bookmarks, reporter);
            if children.is_empty() {
                reporter.report("odf.tracked-change.empty".to_owned(), ModelOutcome::Omitted);
                continue;
            }
        }
        if let InlineDraft::BookmarkStart(index) | InlineDraft::BookmarkEnd(index) = &inline
            && !bookmarks
                .get(*index)
                .is_some_and(|bookmark| bookmark.paired)
        {
            continue;
        }
        if let InlineDraft::Text {
            text,
            properties,
            style_ref,
        } = inline
        {
            push_text_draft(
                &mut normalized,
                &text,
                properties.as_ref(),
                style_ref.as_deref(),
            );
        } else {
            normalized.push(inline);
        }
    }
    *inlines = normalized;
}

fn push_paragraph(
    paragraphs: &mut Vec<ParagraphDraft>,
    paragraph: ParagraphDraft,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    let observed = paragraphs
        .len()
        .checked_add(1)
        .ok_or(OdfError::LimitExceeded {
            limit: "odf_content_paragraphs",
            observed: usize::MAX,
            allowed: limits.max_paragraphs,
        })?;
    enforce("odf_content_paragraphs", observed, limits.max_paragraphs)?;
    paragraphs.push(paragraph);
    Ok(())
}

fn push_paragraph_block(
    paragraphs: &mut Vec<ParagraphDraft>,
    blocks: &mut Vec<BlockDraft>,
    open_tables: &mut [OpenTable],
    open_note: &mut Option<OpenNote>,
    paragraph: ParagraphDraft,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    let index = paragraphs.len();
    push_paragraph(paragraphs, paragraph, limits)?;
    push_block_draft(blocks, open_tables, open_note, BlockDraft::Paragraph(index))
}

#[allow(clippy::too_many_arguments)]
fn collect_style_refs(inlines: &[InlineDraft], out: &mut BTreeSet<String>) {
    for inline in inlines {
        match inline {
            InlineDraft::Text {
                style_ref: Some(name),
                ..
            } => {
                out.insert(name.clone());
            }
            InlineDraft::Hyperlink { inlines, .. } | InlineDraft::Revision { inlines, .. } => {
                collect_style_refs(inlines, out);
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_document(
    version: OdfVersion,
    paragraphs: &[ParagraphDraft],
    blocks: &[BlockDraft],
    notes: &[NoteDraft],
    bookmarks: &[BookmarkDraft],
    list_styles: &ListStyles,
    list_overrides: &BTreeMap<(usize, u8), u16>,
    drawings: &[DrawingDraft],
    anchored_drawings: &[AnchoredDrawingDraft],
    shapes: &[ShapeDraft],
    groups: &[GroupDraft],
    comments: &[CommentDraft],
    named_styles: &BTreeMap<String, RunProperties>,
    named_paragraph_styles: &BTreeMap<String, ParagraphProperties>,
    defaults: &DefaultStyles,
    salt: Option<&[u8]>,
    reporter: &mut Reporter,
) -> Result<Document, OdfError> {
    let mut namespace = 0xcbf2_9ce4_8422_2325_u64;
    hash_bytes(&mut namespace, version.as_str().as_bytes());
    if let Some(salt) = salt {
        hash_bytes(&mut namespace, b"region");
        hash_bytes(&mut namespace, salt);
    }
    for paragraph in paragraphs {
        hash_bytes(&mut namespace, b"p");
        hash_bytes(
            &mut namespace,
            &[paragraph.outline_level.unwrap_or(u8::MAX)],
        );
        if let Some(numbering) = &paragraph.numbering {
            hash_bytes(&mut namespace, b"list");
            hash_bytes(&mut namespace, &numbering.instance.to_le_bytes());
            hash_bytes(&mut namespace, &[numbering.level]);
            if let Some(style_name) = &numbering.style_name {
                hash_bytes(&mut namespace, style_name.as_bytes());
            }
        }
        hash_bytes(
            &mut namespace,
            &[match paragraph.alignment {
                None => u8::MAX,
                Some(Alignment::Start) => 0,
                Some(Alignment::End) => 1,
                Some(Alignment::Center) => 2,
                Some(Alignment::Justify) => 3,
            }],
        );
        for inline in &paragraph.inlines {
            hash_inline_draft(&mut namespace, inline, bookmarks);
        }
    }
    hash_block_drafts(&mut namespace, blocks);
    for note in notes {
        hash_bytes(&mut namespace, b"note");
        hash_bytes(
            &mut namespace,
            match note.kind {
                NoteKind::Footnote => b"footnote".as_slice(),
                NoteKind::Endnote => b"endnote".as_slice(),
            },
        );
        hash_block_drafts(&mut namespace, &note.blocks);
    }
    for comment in comments {
        hash_bytes(&mut namespace, b"comment");
        if let Some(author) = &comment.author {
            hash_bytes(&mut namespace, author.as_bytes());
        }
        if let Some(date) = &comment.date {
            hash_bytes(&mut namespace, date.as_bytes());
        }
        hash_bytes(&mut namespace, comment.body.as_bytes());
    }
    if namespace == 0 {
        namespace = 1;
    }
    let mut ids = IdGenerator::new(namespace);
    let document_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
    let mut definitions = Definitions::default();
    let mut list_levels = BTreeMap::<usize, BTreeMap<u8, OdfListLevel>>::new();
    for paragraph in paragraphs {
        let Some(numbering) = &paragraph.numbering else {
            continue;
        };
        let resolved = numbering
            .style_name
            .as_ref()
            .and_then(|name| list_styles.get(name))
            .and_then(|levels| levels.get(&numbering.level))
            .cloned()
            .unwrap_or_else(|| {
                reporter.report(
                    "odf.list-style.missing-level".to_owned(),
                    ModelOutcome::Degraded,
                );
                OdfListLevel {
                    level: numbering.level,
                    num_fmt: NumberFormat::Bullet,
                    lvl_text: "\u{2022}".to_owned(),
                    start: 1,
                }
            });
        if let Some(previous) = list_levels
            .entry(numbering.instance)
            .or_default()
            .insert(numbering.level, resolved.clone())
            && previous != resolved
        {
            reporter.report(
                "odf.list-style.level-conflict".to_owned(),
                ModelOutcome::Degraded,
            );
        }
    }
    let mut numbering_ids = BTreeMap::new();
    for (instance, levels) in list_levels {
        let abstract_id =
            AbstractNumberingId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        let instance_id =
            NumberingInstanceId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        let mut overrides: Vec<NumberingOverride> = Vec::new();
        for (level, resolved) in &levels {
            let Some(start) = list_overrides.get(&(instance, *level)) else {
                continue;
            };
            if resolved.num_fmt == NumberFormat::Bullet {
                reporter.report("odf.list.item-override".to_owned(), ModelOutcome::Degraded);
                continue;
            }
            overrides.push(NumberingOverride {
                level: *level,
                start: Some(*start),
                definition: None,
            });
        }
        definitions.abstract_numbering.insert(
            abstract_id,
            AbstractNumbering {
                levels: levels
                    .into_values()
                    .map(|level| NumberingLevel {
                        level: level.level,
                        start: level.start,
                        num_fmt: Some(level.num_fmt),
                        lvl_text: Some(level.lvl_text),
                        lvl_jc: Some(LevelJustification::Start),
                        suff: Some(LevelSuffix::Tab),
                        is_lgl: false,
                        paragraph_properties: None,
                        run_properties: None,
                        style_ref: None,
                        pstyle: None,
                        lvl_restart: None,
                        template_code: None,
                        tentative: false,
                        picture_bullet: None,
                    })
                    .collect(),
                multi_level_type: None,
                num_style_link: None,
                style_link: None,
            },
        );
        definitions.numbering.insert(
            instance_id,
            NumberingInstance {
                abstract_ref: abstract_id,
                overrides,
            },
        );
        numbering_ids.insert(instance, instance_id);
    }
    let mut bookmark_ids = Vec::with_capacity(bookmarks.len());
    for bookmark in bookmarks {
        if bookmark.paired {
            let id = BookmarkId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
            definitions.bookmarks.insert(
                id,
                Bookmark {
                    name: bookmark.name.clone(),
                },
            );
            bookmark_ids.push(Some(id));
        } else {
            bookmark_ids.push(None);
        }
    }
    let mut note_ids = Vec::with_capacity(notes.len());
    for _ in notes {
        note_ids.push(NoteId::new(
            ids.next_id().map_err(|_| OdfError::InvalidModel)?,
        ));
    }
    let mut media_ids = Vec::with_capacity(drawings.len());
    for drawing in drawings {
        let media_id = MediaId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        definitions.media.insert(
            media_id,
            MediaReference {
                relationship_id: drawing.part_name.clone(),
                media_type: drawing.media_type.clone(),
                part_name: drawing.part_name.clone(),
            },
        );
        media_ids.push(media_id);
    }
    let mut anchored_media_ids = Vec::with_capacity(anchored_drawings.len());
    for drawing in anchored_drawings {
        let media_id = MediaId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        definitions.media.insert(
            media_id,
            MediaReference {
                relationship_id: drawing.part_name.clone(),
                media_type: drawing.media_type.clone(),
                part_name: drawing.part_name.clone(),
            },
        );
        anchored_media_ids.push(media_id);
    }
    let mut group_media_ids: Vec<Vec<MediaId>> = Vec::with_capacity(groups.len());
    for group in groups {
        let mut per_group = Vec::new();
        collect_group_picture_media(&group.children, &mut definitions, &mut ids, &mut per_group)?;
        group_media_ids.push(per_group);
    }
    let mut comment_ids = Vec::with_capacity(comments.len());
    for comment in comments {
        let comment_id = CommentId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        let blocks = if comment.body.is_empty() {
            Vec::new()
        } else {
            let paragraph_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
            let run_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
            vec![BlockNode::Paragraph(Paragraph {
                id: paragraph_id,
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Run(Run {
                    id: run_id,
                    properties: RunProperties::default().into(),
                    text: comment.body.clone(),
                })],
            })]
        };
        definitions.comments.insert(
            comment_id,
            Comment {
                blocks,
                author: comment.author.clone(),
                date: comment.date.clone(),
                ..Comment::default()
            },
        );
        comment_ids.push(comment_id);
    }
    let mut referenced_styles = BTreeSet::new();
    for paragraph in paragraphs {
        collect_style_refs(&paragraph.inlines, &mut referenced_styles);
    }
    let mut style_ids: BTreeMap<String, StyleId> = BTreeMap::new();
    for name in &referenced_styles {
        let Some(run_props) = named_styles.get(name) else {
            continue;
        };
        let style_id = StyleId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        definitions.styles.insert(
            style_id,
            ModelStyle {
                kind: StyleKind::Character,
                is_default: false,
                name: Some(name.clone()),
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
                run: Some(run_props.clone()),
                table: None,
                table_row: None,
                table_cell: None,
                conditional: Vec::new(),
                custom_style: false,
            },
        );
        style_ids.insert(name.clone(), style_id);
    }
    let mut referenced_paragraph_styles = BTreeSet::new();
    for paragraph in paragraphs {
        if let Some(name) = &paragraph.paragraph_style_ref {
            referenced_paragraph_styles.insert(name.clone());
        }
    }
    let mut paragraph_style_ids: BTreeMap<String, StyleId> = BTreeMap::new();
    for name in &referenced_paragraph_styles {
        let Some(paragraph_props) = named_paragraph_styles.get(name) else {
            continue;
        };
        let style_id = StyleId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        definitions.styles.insert(
            style_id,
            ModelStyle {
                kind: StyleKind::Paragraph,
                is_default: false,
                name: Some(name.clone()),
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
                paragraph: Some(paragraph_props.clone()),
                run: None,
                table: None,
                table_row: None,
                table_cell: None,
                conditional: Vec::new(),
                custom_style: false,
            },
        );
        paragraph_style_ids.insert(name.clone(), style_id);
    }
    for (index, note) in notes.iter().enumerate() {
        let blocks = build_blocks(
            &note.blocks,
            paragraphs,
            &mut ids,
            &bookmark_ids,
            &numbering_ids,
            &note_ids,
            &comment_ids,
            &style_ids,
            &paragraph_style_ids,
            &media_ids,
            drawings,
            &anchored_media_ids,
            anchored_drawings,
            shapes,
            groups,
            &group_media_ids,
        )?;
        match note.kind {
            NoteKind::Footnote => {
                definitions
                    .footnotes
                    .insert(note_ids[index], Note { blocks });
            }
            NoteKind::Endnote => {
                definitions
                    .endnotes
                    .insert(note_ids[index], Note { blocks });
            }
        }
    }
    let body = build_blocks(
        blocks,
        paragraphs,
        &mut ids,
        &bookmark_ids,
        &numbering_ids,
        &note_ids,
        &comment_ids,
        &style_ids,
        &paragraph_style_ids,
        &media_ids,
        drawings,
        &anchored_media_ids,
        anchored_drawings,
        shapes,
        groups,
        &group_media_ids,
    )?;
    definitions.document_defaults = build_document_defaults(defaults);
    Document::new(document_id, body, definitions).map_err(|_| OdfError::InvalidModel)
}

fn build_document_defaults(defaults: &DefaultStyles) -> Option<DocumentDefaults> {
    let paragraph_default = defaults.get(&StyleFamily::Paragraph);
    let text_default = defaults.get(&StyleFamily::Text);
    let paragraph = paragraph_default
        .map(|style| ParagraphProperties {
            alignment: style.alignment,
            ..ParagraphProperties::default()
        })
        .filter(|properties| *properties != ParagraphProperties::default());
    let mut run = RunProperties::default();
    if let Some(style) = paragraph_default {
        merge_run_properties(&mut run, &style.run_properties);
    }
    if let Some(style) = text_default {
        merge_run_properties(&mut run, &style.run_properties);
    }
    let run = Some(run).filter(|properties| *properties != RunProperties::default());
    if paragraph.is_none() && run.is_none() {
        return None;
    }
    Some(DocumentDefaults { paragraph, run })
}

fn hash_block_drafts(hash: &mut u64, blocks: &[BlockDraft]) {
    for block in blocks {
        match block {
            BlockDraft::Paragraph(index) => {
                hash_bytes(hash, b"block-paragraph");
                hash_bytes(hash, &index.to_le_bytes());
            }
            BlockDraft::Table(table) => {
                hash_bytes(hash, b"block-table");
                hash_bytes(hash, &table.columns.to_le_bytes());
                for row in &table.rows {
                    hash_bytes(hash, b"row");
                    hash_bytes(hash, &[u8::from(row.header)]);
                    for slot in &row.slots {
                        match slot {
                            TableSlotDraft::Covered => hash_bytes(hash, b"covered"),
                            TableSlotDraft::Cell(cell) => {
                                hash_bytes(hash, b"cell");
                                hash_bytes(hash, &cell.column_span.to_le_bytes());
                                hash_bytes(hash, &cell.row_span.to_le_bytes());
                                hash_block_drafts(hash, &cell.blocks);
                            }
                        }
                    }
                }
            }
            BlockDraft::Toc(toc) => {
                hash_bytes(hash, b"block-toc");
                if let Some(name) = &toc.name {
                    hash_bytes(hash, name.as_bytes());
                }
                hash_block_drafts(hash, &toc.blocks);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_blocks(
    drafts: &[BlockDraft],
    paragraphs: &[ParagraphDraft],
    ids: &mut IdGenerator,
    bookmark_ids: &[Option<BookmarkId>],
    numbering_ids: &BTreeMap<usize, NumberingInstanceId>,
    note_ids: &[NoteId],
    comment_ids: &[CommentId],
    style_ids: &BTreeMap<String, StyleId>,
    paragraph_style_ids: &BTreeMap<String, StyleId>,
    media_ids: &[MediaId],
    drawings: &[DrawingDraft],
    anchored_media_ids: &[MediaId],
    anchored_drawings: &[AnchoredDrawingDraft],
    shapes: &[ShapeDraft],
    groups: &[GroupDraft],
    group_media_ids: &[Vec<MediaId>],
) -> Result<Vec<BlockNode>, OdfError> {
    let mut blocks = Vec::with_capacity(drafts.len());
    for draft in drafts {
        blocks.push(match draft {
            BlockDraft::Paragraph(index) => BlockNode::Paragraph(build_paragraph(
                paragraphs.get(*index).ok_or(OdfError::InvalidModel)?,
                ids,
                bookmark_ids,
                numbering_ids,
                note_ids,
                comment_ids,
                style_ids,
                paragraph_style_ids,
                media_ids,
                drawings,
                anchored_media_ids,
                anchored_drawings,
                shapes,
                groups,
                group_media_ids,
            )?),
            BlockDraft::Table(table) => BlockNode::Table(Box::new(build_table(
                table,
                paragraphs,
                ids,
                bookmark_ids,
                numbering_ids,
                note_ids,
                comment_ids,
                style_ids,
                paragraph_style_ids,
                media_ids,
                drawings,
                anchored_media_ids,
                anchored_drawings,
                shapes,
                groups,
                group_media_ids,
            )?)),
            BlockDraft::Toc(toc) => {
                let id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                let inner = build_blocks(
                    &toc.blocks,
                    paragraphs,
                    ids,
                    bookmark_ids,
                    numbering_ids,
                    note_ids,
                    comment_ids,
                    style_ids,
                    paragraph_style_ids,
                    media_ids,
                    drawings,
                    anchored_media_ids,
                    anchored_drawings,
                    shapes,
                    groups,
                    group_media_ids,
                )?;
                BlockNode::Sdt(Box::new(BlockSdt {
                    id,
                    properties: SdtProperties {
                        control_kind: Some(SdtControlKind::BuildingBlockGallery),
                        gallery: Some("Table of Contents".to_owned()),
                        category: Some("General".to_owned()),
                        tag: toc.name.clone(),
                        ..SdtProperties::default()
                    },
                    blocks: inner,
                }))
            }
        });
    }
    Ok(blocks)
}

#[allow(clippy::too_many_arguments)]
fn build_paragraph(
    draft: &ParagraphDraft,
    ids: &mut IdGenerator,
    bookmark_ids: &[Option<BookmarkId>],
    numbering_ids: &BTreeMap<usize, NumberingInstanceId>,
    note_ids: &[NoteId],
    comment_ids: &[CommentId],
    style_ids: &BTreeMap<String, StyleId>,
    paragraph_style_ids: &BTreeMap<String, StyleId>,
    media_ids: &[MediaId],
    drawings: &[DrawingDraft],
    anchored_media_ids: &[MediaId],
    anchored_drawings: &[AnchoredDrawingDraft],
    shapes: &[ShapeDraft],
    groups: &[GroupDraft],
    group_media_ids: &[Vec<MediaId>],
) -> Result<Paragraph, OdfError> {
    let id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
    let properties = ParagraphProperties {
        outline_level: draft.outline_level,
        alignment: draft.alignment,
        numbering: draft.numbering.as_ref().map(|numbering| NumberingRef {
            instance: numbering_ids[&numbering.instance],
            level: numbering.level,
        }),
        style_ref: draft
            .paragraph_style_ref
            .as_ref()
            .and_then(|name| paragraph_style_ids.get(name).copied()),
        ..draft.paragraph_properties.clone()
    };
    Ok(Paragraph {
        id,
        properties: properties.into(),
        inlines: build_inlines(
            &draft.inlines,
            ids,
            bookmark_ids,
            note_ids,
            comment_ids,
            style_ids,
            media_ids,
            drawings,
            anchored_media_ids,
            anchored_drawings,
            shapes,
            groups,
            group_media_ids,
        )?,
    })
}

fn build_empty_paragraph(ids: &mut IdGenerator) -> Result<BlockNode, OdfError> {
    Ok(BlockNode::Paragraph(Paragraph {
        id: ids.next_id().map_err(|_| OdfError::InvalidModel)?,
        properties: ParagraphProperties::default().into(),
        inlines: Vec::new(),
    }))
}

#[allow(clippy::too_many_arguments)]
fn build_table(
    draft: &TableDraft,
    paragraphs: &[ParagraphDraft],
    ids: &mut IdGenerator,
    bookmark_ids: &[Option<BookmarkId>],
    numbering_ids: &BTreeMap<usize, NumberingInstanceId>,
    note_ids: &[NoteId],
    comment_ids: &[CommentId],
    style_ids: &BTreeMap<String, StyleId>,
    paragraph_style_ids: &BTreeMap<String, StyleId>,
    media_ids: &[MediaId],
    drawings: &[DrawingDraft],
    anchored_media_ids: &[MediaId],
    anchored_drawings: &[AnchoredDrawingDraft],
    shapes: &[ShapeDraft],
    groups: &[GroupDraft],
    group_media_ids: &[Vec<MediaId>],
) -> Result<Table, OdfError> {
    let owners = table_owners(draft)?;
    let id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
    let mut rows = Vec::with_capacity(draft.rows.len());
    for (row_index, row) in draft.rows.iter().enumerate() {
        let row_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
        let mut cells = Vec::new();
        for (column_index, slot) in row.slots.iter().enumerate() {
            match slot {
                TableSlotDraft::Cell(cell) => {
                    let mut blocks = build_blocks(
                        &cell.blocks,
                        paragraphs,
                        ids,
                        bookmark_ids,
                        numbering_ids,
                        note_ids,
                        comment_ids,
                        style_ids,
                        paragraph_style_ids,
                        media_ids,
                        drawings,
                        anchored_media_ids,
                        anchored_drawings,
                        shapes,
                        groups,
                        group_media_ids,
                    )?;
                    if blocks.is_empty() {
                        blocks.push(build_empty_paragraph(ids)?);
                    }
                    cells.push(TableCell {
                        id: ids.next_id().map_err(|_| OdfError::InvalidModel)?,
                        properties: TableCellProperties {
                            grid_span: (cell.column_span > 1).then_some(cell.column_span),
                            vertical_merge: (cell.row_span > 1).then_some(VerticalMerge::Restart),
                            shading: Shading {
                                fill: cell.shading_fill,
                                ..Shading::default()
                            },
                            vertical_alignment: cell.vertical_alignment,
                            borders: cell.borders.clone(),
                            margins: cell.margins,
                            ..TableCellProperties::default()
                        },
                        blocks,
                    });
                }
                TableSlotDraft::Covered => {
                    let (anchor_row, anchor_column) = owners
                        .get(&(row_index, column_index))
                        .copied()
                        .ok_or(OdfError::InvalidModel)?;
                    if row_index > anchor_row && column_index == anchor_column {
                        let anchor = match draft.rows[anchor_row].slots.get(anchor_column) {
                            Some(TableSlotDraft::Cell(cell)) => cell,
                            _ => return Err(OdfError::InvalidModel),
                        };
                        cells.push(TableCell {
                            id: ids.next_id().map_err(|_| OdfError::InvalidModel)?,
                            properties: TableCellProperties {
                                grid_span: (anchor.column_span > 1).then_some(anchor.column_span),
                                vertical_merge: Some(VerticalMerge::Continue),
                                ..TableCellProperties::default()
                            },
                            blocks: vec![build_empty_paragraph(ids)?],
                        });
                    }
                }
            }
        }
        if cells.is_empty() {
            return Err(OdfError::InvalidModel);
        }
        rows.push(TableRow {
            id: row_id,
            properties: TableRowProperties {
                header: row.header,
                height: row.height,
                ..TableRowProperties::default()
            },
            cells,
        });
    }
    Ok(Table {
        id,
        grid: (0..draft.columns)
            .map(|index| GridColumn {
                width_twips: draft.column_widths.get(index).copied().flatten(),
            })
            .collect(),
        grid_change: None,
        properties: TableProperties {
            alignment: draft.alignment,
            width: draft.width,
            ..TableProperties::default()
        },
        rows,
    })
}

fn table_owners(table: &TableDraft) -> Result<TableOwners, OdfError> {
    let mut owners = BTreeMap::new();
    for (row_index, row) in table.rows.iter().enumerate() {
        for (column_index, slot) in row.slots.iter().enumerate() {
            let TableSlotDraft::Cell(cell) = slot else {
                continue;
            };
            let row_end = row_index
                .checked_add(cell.row_span as usize)
                .ok_or(OdfError::InvalidModel)?;
            let column_end = column_index
                .checked_add(cell.column_span as usize)
                .ok_or(OdfError::InvalidModel)?;
            for covered_row in row_index..row_end {
                for covered_column in column_index..column_end {
                    owners.insert((covered_row, covered_column), (row_index, column_index));
                }
            }
        }
    }
    Ok(owners)
}

fn hash_inline_draft(hash: &mut u64, inline: &InlineDraft, bookmarks: &[BookmarkDraft]) {
    match inline {
        InlineDraft::Text {
            text,
            properties,
            style_ref,
        } => {
            hash_bytes(hash, b"t");
            hash_bytes(hash, text.as_bytes());
            hash_run_properties(hash, properties.as_ref());
            if let Some(style_ref) = style_ref {
                hash_bytes(hash, style_ref.as_bytes());
            }
        }
        InlineDraft::Tab => hash_bytes(hash, b"tab"),
        InlineDraft::LineBreak => hash_bytes(hash, b"br"),
        InlineDraft::Hyperlink { target, inlines } => {
            hash_bytes(hash, b"link");
            match target {
                HyperlinkTarget::External(target) => {
                    hash_bytes(hash, b"external");
                    hash_bytes(hash, target.url.as_bytes());
                }
                HyperlinkTarget::Internal(target) => {
                    hash_bytes(hash, b"internal");
                    hash_bytes(hash, target.anchor.as_bytes());
                }
            }
            for inline in inlines {
                hash_inline_draft(hash, inline, bookmarks);
            }
        }
        InlineDraft::BookmarkStart(index) | InlineDraft::BookmarkEnd(index) => {
            if bookmarks
                .get(*index)
                .is_some_and(|bookmark| bookmark.paired)
            {
                hash_bytes(
                    hash,
                    if matches!(inline, InlineDraft::BookmarkStart(_)) {
                        b"bookmark-start".as_slice()
                    } else {
                        b"bookmark-end".as_slice()
                    },
                );
                hash_bytes(hash, bookmarks[*index].name.as_bytes());
            }
        }
        InlineDraft::NoteReference { index, kind } => {
            hash_bytes(hash, b"note-reference");
            hash_bytes(hash, &index.to_le_bytes());
            hash_bytes(
                hash,
                match kind {
                    NoteKind::Footnote => b"footnote".as_slice(),
                    NoteKind::Endnote => b"endnote".as_slice(),
                },
            );
        }
        InlineDraft::Drawing(index) => {
            hash_bytes(hash, b"drawing");
            hash_bytes(hash, &index.to_le_bytes());
        }
        InlineDraft::AnchoredDrawing(index) => {
            hash_bytes(hash, b"anchored-drawing");
            hash_bytes(hash, &index.to_le_bytes());
        }
        InlineDraft::Shape(index) => {
            hash_bytes(hash, b"shape");
            hash_bytes(hash, &index.to_le_bytes());
        }
        InlineDraft::Group(index) => {
            hash_bytes(hash, b"group");
            hash_bytes(hash, &index.to_le_bytes());
        }
        InlineDraft::Field(kind) => {
            hash_bytes(hash, b"field");
            hash_bytes(hash, field_instruction(kind).as_bytes());
        }
        InlineDraft::CommentReference(index) => {
            hash_bytes(hash, b"comment-reference");
            hash_bytes(hash, &index.to_le_bytes());
        }
        InlineDraft::TextBox { body, extent } => {
            hash_bytes(hash, b"text-box");
            hash_bytes(hash, body.as_bytes());
            if let Some((width, height)) = extent {
                hash_bytes(hash, &width.to_le_bytes());
                hash_bytes(hash, &height.to_le_bytes());
            }
        }
        InlineDraft::FormField(control) => {
            hash_bytes(hash, b"form-field");
            if let Some(name) = &control.name {
                hash_bytes(hash, name.as_bytes());
            }
            match &control.kind {
                FormControlKind::Text => hash_bytes(hash, b"text"),
                FormControlKind::CheckBox { checked } => {
                    hash_bytes(hash, b"checkbox");
                    hash_bytes(hash, &[u8::from(checked.unwrap_or(false))]);
                }
                FormControlKind::DropDown { entries } => {
                    hash_bytes(hash, b"dropdown");
                    for entry in entries {
                        hash_bytes(hash, entry.as_bytes());
                    }
                }
            }
        }
        InlineDraft::Revision {
            kind,
            author,
            date,
            revision_id,
            inlines,
        } => {
            hash_bytes(hash, b"revision");
            hash_bytes(
                hash,
                match kind {
                    RevisionKind::Insertion => b"ins".as_slice(),
                    RevisionKind::Deletion => b"del".as_slice(),
                    RevisionKind::MoveFrom => b"mvf".as_slice(),
                    RevisionKind::MoveTo => b"mvt".as_slice(),
                },
            );
            for value in [author, date, revision_id].into_iter().flatten() {
                hash_bytes(hash, value.as_bytes());
            }
            for inline in inlines {
                hash_inline_draft(hash, inline, bookmarks);
            }
        }
    }
}

fn hash_run_properties(hash: &mut u64, properties: &RunProperties) {
    for value in [
        properties.bold,
        properties.italic,
        properties.underline,
        properties.strike,
    ] {
        hash_bytes(
            hash,
            &[match value {
                None => u8::MAX,
                Some(false) => 0,
                Some(true) => 1,
            }],
        );
    }
    match properties.color {
        Some(Color::Rgb(color)) => hash_bytes(hash, &[color.r, color.g, color.b]),
        _ => hash_bytes(hash, b"no-rgb"),
    }
    hash_bytes(
        hash,
        &properties
            .size_half_points
            .unwrap_or(u32::MAX)
            .to_le_bytes(),
    );
}

fn collect_group_picture_media(
    drafts: &[GroupChildDraft],
    definitions: &mut Definitions,
    ids: &mut IdGenerator,
    out: &mut Vec<MediaId>,
) -> Result<(), OdfError> {
    for child in drafts {
        match child {
            GroupChildDraft::Picture(picture) => {
                let media_id = MediaId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
                definitions.media.insert(
                    media_id,
                    MediaReference {
                        relationship_id: picture.part_name.clone(),
                        media_type: picture.media_type.clone(),
                        part_name: picture.part_name.clone(),
                    },
                );
                out.push(media_id);
            }
            GroupChildDraft::Group(nested) => {
                collect_group_picture_media(nested, definitions, ids, out)?;
            }
            GroupChildDraft::Shape(_) => {}
        }
    }
    Ok(())
}

fn build_group_children(
    drafts: &[GroupChildDraft],
    base_x: i64,
    base_y: i64,
    ids: &mut IdGenerator,
    media: &[MediaId],
    media_cursor: &mut usize,
) -> Result<Vec<GroupChild>, OdfError> {
    let mut children = Vec::with_capacity(drafts.len());
    for child in drafts {
        match child {
            GroupChildDraft::Shape(shape) => {
                let child_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                children.push(GroupChild::Shape(GroupShape {
                    hyperlink: None,
                    id: child_id,
                    offset: PointEmu {
                        x_emu: shape.abs_x_emu - base_x,
                        y_emu: shape.abs_y_emu - base_y,
                    },
                    extent: Extent {
                        width_emu: shape.width_emu,
                        height_emu: shape.height_emu,
                    },
                    geometry: shape.geometry,
                    preset: None,
                    adjustments: Vec::new(),
                    path: None,
                    fill: shape.fill.clone(),
                    stroke: shape.stroke.map(|stroke| ShapeStroke {
                        color: rgb_to_rgba(stroke.color),
                        width_emu: stroke.width_emu,
                        dash: stroke.dash,
                        head_end: None,
                        tail_end: None,
                    }),
                    flip_h: shape.flip_h,
                    flip_v: shape.flip_v,
                    rotation: None,
                    shadow: None,
                }));
            }
            GroupChildDraft::Picture(picture) => {
                let child_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                let media_id = *media.get(*media_cursor).ok_or(OdfError::InvalidModel)?;
                *media_cursor += 1;
                children.push(GroupChild::Picture(GroupPicture {
                    hyperlink: None,
                    opacity: None,
                    id: child_id,
                    media: media_id,
                    offset: PointEmu {
                        x_emu: picture.abs_x_emu - base_x,
                        y_emu: picture.abs_y_emu - base_y,
                    },
                    extent: Extent {
                        width_emu: picture.width_emu,
                        height_emu: picture.height_emu,
                    },
                    descr: picture.descr.clone(),
                    crop: None,
                    border: None,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                }));
            }
            GroupChildDraft::Group(nested) => {
                let (nmin_x, nmin_y, nmax_x, nmax_y) =
                    group_children_bbox(nested).ok_or(OdfError::InvalidModel)?;
                let nested_extent = Extent {
                    width_emu: nmax_x - nmin_x,
                    height_emu: nmax_y - nmin_y,
                };
                let group_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                let nested_children =
                    build_group_children(nested, nmin_x, nmin_y, ids, media, media_cursor)?;
                children.push(GroupChild::Group(Box::new(WordprocessingGroup {
                    hyperlink: None,
                    id: group_id,
                    anchor: None,
                    relative_height: None,
                    extent: nested_extent,
                    transform: GroupTransform {
                        offset: PointEmu {
                            x_emu: nmin_x - base_x,
                            y_emu: nmin_y - base_y,
                        },
                        extent: nested_extent,
                        child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                        child_extent: nested_extent,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    },
                    children: nested_children,
                })));
            }
        }
    }
    Ok(children)
}

#[allow(clippy::too_many_arguments)]
fn build_inlines(
    drafts: &[InlineDraft],
    ids: &mut IdGenerator,
    bookmark_ids: &[Option<BookmarkId>],
    note_ids: &[NoteId],
    comment_ids: &[CommentId],
    style_ids: &BTreeMap<String, StyleId>,
    media_ids: &[MediaId],
    drawings: &[DrawingDraft],
    anchored_media_ids: &[MediaId],
    anchored_drawings: &[AnchoredDrawingDraft],
    shapes: &[ShapeDraft],
    groups: &[GroupDraft],
    group_media_ids: &[Vec<MediaId>],
) -> Result<Vec<InlineNode>, OdfError> {
    let mut inlines = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let bookmark = match draft {
            InlineDraft::BookmarkStart(index) | InlineDraft::BookmarkEnd(index) => {
                bookmark_ids.get(*index).copied().flatten()
            }
            _ => None,
        };
        if matches!(
            draft,
            InlineDraft::BookmarkStart(_) | InlineDraft::BookmarkEnd(_)
        ) && bookmark.is_none()
        {
            continue;
        }
        let id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
        inlines.push(match draft {
            InlineDraft::Text {
                text,
                properties,
                style_ref,
            } => {
                let mut properties = properties.as_ref().clone();
                if let Some(name) = style_ref {
                    properties.style_ref = style_ids.get(name).copied();
                }
                InlineNode::Run(Run {
                    id,
                    properties: properties.into(),
                    text: text.clone(),
                })
            }
            InlineDraft::Tab => InlineNode::Tab(Tab { id }),
            InlineDraft::LineBreak => InlineNode::Break(Break {
                id,
                kind: BreakKind::Line,
            }),
            InlineDraft::Hyperlink {
                target,
                inlines: children,
            } => InlineNode::Hyperlink(Box::new(Hyperlink {
                id,
                target: target.clone(),
                tooltip: None,
                inlines: build_inlines(
                    children,
                    ids,
                    bookmark_ids,
                    note_ids,
                    comment_ids,
                    style_ids,
                    media_ids,
                    drawings,
                    anchored_media_ids,
                    anchored_drawings,
                    shapes,
                    groups,
                    group_media_ids,
                )?,
                history: false,
            })),
            InlineDraft::BookmarkStart(_) => InlineNode::BookmarkStart(BookmarkStart {
                id,
                bookmark: bookmark.ok_or(OdfError::InvalidModel)?,
            }),
            InlineDraft::BookmarkEnd(_) => InlineNode::BookmarkEnd(BookmarkEnd {
                id,
                bookmark: bookmark.ok_or(OdfError::InvalidModel)?,
            }),
            InlineDraft::NoteReference { index, kind } => {
                InlineNode::NoteReference(NoteReference {
                    id,
                    kind: *kind,
                    note: *note_ids.get(*index).ok_or(OdfError::InvalidModel)?,
                })
            }
            InlineDraft::Drawing(index) => {
                let media = *media_ids.get(*index).ok_or(OdfError::InvalidModel)?;
                let draft = drawings.get(*index).ok_or(OdfError::InvalidModel)?;
                let extent = match (draft.width_emu, draft.height_emu) {
                    (Some(width_emu), Some(height_emu)) => Some(Extent {
                        width_emu,
                        height_emu,
                    }),
                    _ => None,
                };
                InlineNode::Drawing(Box::new(Drawing {
                    hyperlink: None,
                    opacity: None,
                    id,
                    media,
                    extent,
                    descr: draft.descr.clone(),
                    crop: None,
                    border: None,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                }))
            }
            InlineDraft::AnchoredDrawing(index) => {
                let media = *anchored_media_ids
                    .get(*index)
                    .ok_or(OdfError::InvalidModel)?;
                let draft = anchored_drawings
                    .get(*index)
                    .ok_or(OdfError::InvalidModel)?;
                InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
                    hyperlink: None,
                    opacity: None,
                    id,
                    media,
                    extent: Extent {
                        width_emu: draft.width_emu,
                        height_emu: draft.height_emu,
                    },
                    anchor: DrawingAnchor {
                        horizontal: AnchorHorizontal {
                            relative_from: draft.horizontal_rel,
                            position: match draft.horizontal_align {
                                Some(align) => HorizontalPosition::Align(align),
                                None => HorizontalPosition::Offset(draft.horizontal_offset_emu),
                            },
                        },
                        vertical: AnchorVertical {
                            relative_from: draft.vertical_rel,
                            position: match draft.vertical_align {
                                Some(align) => VerticalPosition::Align(align),
                                None => VerticalPosition::Offset(draft.vertical_offset_emu),
                            },
                        },
                        wrap: draft.wrap,
                        wrap_text: None,
                        wrap_distances: WrapDistances {
                            top_emu: draft.wrap_top_emu,
                            bottom_emu: draft.wrap_bottom_emu,
                            start_emu: draft.wrap_start_emu,
                            end_emu: draft.wrap_end_emu,
                        },
                        wrap_polygon: None,
                        behind_doc: draft.behind_doc,
                        allow_overlap: true,
                    },
                    descr: draft.descr.clone(),
                    relative_height: draft.relative_height,
                    crop: None,
                    border: draft.border.map(|(color, width_emu)| ShapeStroke {
                        color: rgb_to_rgba(color),
                        width_emu,
                        dash: None,
                        head_end: None,
                        tail_end: None,
                    }),
                    flip_h: draft.flip_h,
                    flip_v: draft.flip_v,
                    rotation: None,
                }))
            }
            InlineDraft::Shape(index) => {
                let draft = shapes.get(*index).ok_or(OdfError::InvalidModel)?;
                let extent = Extent {
                    width_emu: draft.width_emu,
                    height_emu: draft.height_emu,
                };
                let shape_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                InlineNode::Group(Box::new(WordprocessingGroup {
                    hyperlink: None,
                    id,
                    anchor: Some(DrawingAnchor {
                        horizontal: AnchorHorizontal {
                            relative_from: draft.horizontal_rel,
                            position: HorizontalPosition::Offset(draft.horizontal_offset_emu),
                        },
                        vertical: AnchorVertical {
                            relative_from: draft.vertical_rel,
                            position: VerticalPosition::Offset(draft.vertical_offset_emu),
                        },
                        wrap: draft.wrap,
                        wrap_text: None,
                        wrap_distances: WrapDistances::default(),
                        wrap_polygon: None,
                        behind_doc: draft.behind_doc,
                        allow_overlap: true,
                    }),
                    relative_height: draft.relative_height,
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
                        id: shape_id,
                        offset: PointEmu { x_emu: 0, y_emu: 0 },
                        extent,
                        geometry: draft.geometry,
                        preset: None,
                        adjustments: Vec::new(),
                        path: None,
                        fill: draft.fill.clone(),
                        stroke: draft.stroke.map(|stroke| ShapeStroke {
                            color: rgb_to_rgba(stroke.color),
                            width_emu: stroke.width_emu,
                            dash: stroke.dash,
                            head_end: None,
                            tail_end: None,
                        }),
                        flip_h: draft.flip_h,
                        flip_v: draft.flip_v,
                        rotation: None,
                        shadow: None,
                    })],
                }))
            }
            InlineDraft::Group(index) => {
                let draft = groups.get(*index).ok_or(OdfError::InvalidModel)?;
                let (min_x, min_y, max_x, max_y) =
                    group_children_bbox(&draft.children).ok_or(OdfError::InvalidModel)?;
                let extent = Extent {
                    width_emu: max_x - min_x,
                    height_emu: max_y - min_y,
                };
                let picture_media = group_media_ids.get(*index).ok_or(OdfError::InvalidModel)?;
                let mut media_cursor = 0_usize;
                let children = build_group_children(
                    &draft.children,
                    min_x,
                    min_y,
                    ids,
                    picture_media,
                    &mut media_cursor,
                )?;
                InlineNode::Group(Box::new(WordprocessingGroup {
                    hyperlink: None,
                    id,
                    anchor: Some(DrawingAnchor {
                        horizontal: AnchorHorizontal {
                            relative_from: draft.horizontal_rel,
                            position: HorizontalPosition::Offset(min_x),
                        },
                        vertical: AnchorVertical {
                            relative_from: draft.vertical_rel,
                            position: VerticalPosition::Offset(min_y),
                        },
                        wrap: draft.wrap,
                        wrap_text: None,
                        wrap_distances: WrapDistances::default(),
                        wrap_polygon: None,
                        behind_doc: draft.behind_doc,
                        allow_overlap: true,
                    }),
                    relative_height: draft.relative_height,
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
                    children,
                }))
            }
            InlineDraft::Field(kind) => InlineNode::Field(Box::new(Field {
                id,
                instruction: field_instruction(kind),
                kind: kind.clone(),
                inlines: Vec::new(),
                form: None,
                update: FieldUpdateState::default(),
            })),
            InlineDraft::CommentReference(index) => {
                InlineNode::CommentReference(CommentReference {
                    id,
                    comment: *comment_ids.get(*index).ok_or(OdfError::InvalidModel)?,
                })
            }
            InlineDraft::TextBox { body, extent } => {
                let paragraph_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                let inlines = if body.is_empty() {
                    Vec::new()
                } else {
                    let run_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                    vec![InlineNode::Run(Run {
                        id: run_id,
                        properties: RunProperties::default().into(),
                        text: body.clone(),
                    })]
                };
                InlineNode::TextBox(Box::new(TextBox {
                    hyperlink: None,
                    id,
                    anchor: None,
                    relative_height: None,
                    extent: extent.map(|(width_emu, height_emu)| Extent {
                        width_emu,
                        height_emu,
                    }),
                    fill: None,
                    border: None,
                    body_properties: Default::default(),
                    blocks: vec![BlockNode::Paragraph(Paragraph {
                        id: paragraph_id,
                        properties: ParagraphProperties::default().into(),
                        inlines,
                    })],
                    shadow: None,
                }))
            }
            InlineDraft::FormField(control) => {
                let (instruction, kind) = match &control.kind {
                    FormControlKind::Text => (
                        "FORMTEXT",
                        FormFieldKind::TextInput(FormTextInput::default()),
                    ),
                    FormControlKind::CheckBox { checked } => (
                        "FORMCHECKBOX",
                        FormFieldKind::CheckBox(FormCheckBox {
                            size: None,
                            default: None,
                            checked: *checked,
                        }),
                    ),
                    FormControlKind::DropDown { entries } => (
                        "FORMDROPDOWN",
                        FormFieldKind::DropDown(FormDropDown {
                            result: None,
                            entries: entries.clone(),
                        }),
                    ),
                };
                InlineNode::Field(Box::new(Field {
                    id,
                    instruction: instruction.to_owned(),
                    kind: FieldKind::Other {
                        keyword: instruction.to_owned(),
                    },
                    inlines: Vec::new(),
                    update: FieldUpdateState::default(),
                    form: Some(FormFieldData {
                        name: control.name.clone(),
                        enabled: None,
                        calc_on_exit: None,
                        help_text: None,
                        status_text: None,
                        entry_macro: None,
                        exit_macro: None,
                        kind,
                    }),
                }))
            }
            InlineDraft::Revision {
                kind,
                author,
                date,
                revision_id,
                inlines: children,
            } => InlineNode::Revision(Box::new(Revision {
                id,
                kind: *kind,
                author: author.clone(),
                date: date.clone(),
                revision_id: revision_id.clone(),
                editor_group: None,
                inlines: build_inlines(
                    children,
                    ids,
                    bookmark_ids,
                    note_ids,
                    comment_ids,
                    style_ids,
                    media_ids,
                    drawings,
                    anchored_media_ids,
                    anchored_drawings,
                    shapes,
                    groups,
                    group_media_ids,
                )?,
            })),
        });
    }
    Ok(inlines)
}

pub(crate) fn field_instruction(kind: &FieldKind) -> String {
    match kind {
        FieldKind::Page => "PAGE".to_owned(),
        FieldKind::NumPages => "NUMPAGES".to_owned(),
        FieldKind::Date { .. } => "DATE".to_owned(),
        FieldKind::Time { .. } => "TIME".to_owned(),
        FieldKind::Ref { bookmark } => format!("REF {bookmark}"),
        FieldKind::PageRef { bookmark } => format!("PAGEREF {bookmark}"),
        FieldKind::Seq { name } => format!("SEQ {name}"),
        _ => "FIELD".to_owned(),
    }
}

fn hash_bytes(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    *hash ^= 0xff;
    *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
}

fn read_version(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<OdfVersion, OdfError> {
    let mut version = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Office && local.as_ref() == b"version" {
            version = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    OdfVersion::parse(version.as_deref().ok_or(OdfError::UnsupportedVersion)?)
}

fn count_and_report_attributes(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        if is_namespace_declaration(&attribute) {
            continue;
        }
        reporter.report(
            attribute_feature(reader, &attribute),
            ModelOutcome::Degraded,
        );
    }
    Ok(())
}

fn count_attributes_only(
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
    }
    Ok(())
}

fn count_attribute(
    attribute: &quick_xml::events::attributes::Attribute<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    enforce(
        "odf_content_xml_name_bytes",
        attribute.key.as_ref().len(),
        limits.max_xml_name_bytes,
    )?;
    *attributes = checked_increment(*attributes)?;
    enforce(
        "odf_content_xml_attributes",
        *attributes,
        limits.max_xml_attributes,
    )?;
    *attribute_bytes =
        attribute_bytes
            .checked_add(attribute.value.len())
            .ok_or(OdfError::LimitExceeded {
                limit: "odf_content_xml_attribute_bytes",
                observed: usize::MAX,
                allowed: limits.max_xml_attribute_bytes,
            })?;
    enforce(
        "odf_content_xml_attribute_bytes",
        *attribute_bytes,
        limits.max_xml_attribute_bytes,
    )
}

fn validate_name(element: &BytesStart<'_>, limits: OdfImportLimits) -> Result<(), OdfError> {
    enforce(
        "odf_content_xml_name_bytes",
        element.name().as_ref().len(),
        limits.max_xml_name_bytes,
    )
}

fn checked_increment(value: usize) -> Result<usize, OdfError> {
    value.checked_add(1).ok_or(OdfError::MalformedContent)
}

fn enforce(limit: &'static str, observed: usize, allowed: usize) -> Result<(), OdfError> {
    if observed > allowed {
        Err(OdfError::LimitExceeded {
            limit,
            observed,
            allowed,
        })
    } else {
        Ok(())
    }
}

fn check_cancelled(cancellation: &CancellationToken) -> Result<(), OdfError> {
    if cancellation.is_cancelled() {
        Err(OdfError::Cancelled)
    } else {
        Ok(())
    }
}

fn decode_attribute(
    attribute: &quick_xml::events::attributes::Attribute<'_>,
) -> Result<String, OdfError> {
    let raw =
        core::str::from_utf8(attribute.value.as_ref()).map_err(|_| OdfError::MalformedContent)?;
    quick_xml::escape::unescape(raw)
        .map(|value| value.into_owned())
        .map_err(|_| OdfError::MalformedContent)
}

pub(crate) fn decode_reference(reference: &BytesRef<'_>) -> Result<String, OdfError> {
    let name = reference.decode().map_err(|_| OdfError::MalformedContent)?;
    let encoded = format!("&{name};");
    quick_xml::escape::unescape(&encoded)
        .map(|value| value.into_owned())
        .map_err(|_| OdfError::MalformedContent)
}

fn resolved_name(reader: &NsReader<&[u8]>, element: &BytesStart<'_>) -> ResolvedName {
    let (namespace, local) = reader.resolver().resolve_element(element.name());
    ResolvedName {
        namespace: namespace_kind(&namespace),
        local: local.as_ref().to_vec(),
    }
}

fn is_name(name: &ResolvedName, namespace: NamespaceKind, local: &[u8]) -> bool {
    name.namespace == namespace && name.local == local
}

fn namespace_kind(namespace: &ResolveResult<'_>) -> NamespaceKind {
    match namespace {
        ResolveResult::Bound(Namespace(value)) if *value == OFFICE_NS => NamespaceKind::Office,
        ResolveResult::Bound(Namespace(value)) if *value == TEXT_NS => NamespaceKind::Text,
        ResolveResult::Bound(Namespace(value)) if *value == SCRIPT_NS => NamespaceKind::Script,
        ResolveResult::Bound(Namespace(value)) if *value == XLINK_NS => NamespaceKind::Xlink,
        ResolveResult::Bound(Namespace(value)) if *value == STYLE_NS => NamespaceKind::Style,
        ResolveResult::Bound(Namespace(value)) if *value == FO_NS => NamespaceKind::Fo,
        ResolveResult::Bound(Namespace(value)) if *value == TABLE_NS => NamespaceKind::Table,
        ResolveResult::Bound(Namespace(value)) if *value == DRAW_NS => NamespaceKind::Draw,
        ResolveResult::Bound(Namespace(value)) if *value == SVG_NS => NamespaceKind::Svg,
        ResolveResult::Bound(Namespace(value)) if *value == DC_NS => NamespaceKind::Dc,
        ResolveResult::Bound(Namespace(value)) if *value == FORM_NS => NamespaceKind::Form,
        _ => NamespaceKind::Foreign,
    }
}

fn is_office_body_kind(name: &ResolvedName) -> bool {
    name.namespace == NamespaceKind::Office
        && matches!(
            name.local.as_slice(),
            b"spreadsheet" | b"presentation" | b"drawing" | b"chart" | b"database"
        )
}

fn is_active(name: &ResolvedName) -> bool {
    (name.namespace == NamespaceKind::Office && name.local == b"scripts")
        || (name.namespace == NamespaceKind::Script && name.local == b"event-listener")
}

const ACTIVE_CONTENT_FINDING: &str = "odf.security.active-content-dropped";

fn field_kind_for(name: &ResolvedName) -> Option<FieldKind> {
    if name.namespace != NamespaceKind::Text {
        return None;
    }
    match name.local.as_slice() {
        b"page-number" => Some(FieldKind::Page),
        b"page-count" => Some(FieldKind::NumPages),
        b"date" => Some(FieldKind::Date { format: None }),
        b"time" => Some(FieldKind::Time { format: None }),
        _ => None,
    }
}

fn is_field_name(name: &ResolvedName) -> bool {
    field_kind_for(name).is_some()
        || (name.namespace == NamespaceKind::Text
            && matches!(name.local.as_slice(), b"bookmark-ref" | b"sequence"))
}

fn read_field_kind(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
) -> Result<Option<FieldKind>, OdfError> {
    if let Some(kind) = field_kind_for(name) {
        return Ok(Some(kind));
    }
    if name.namespace != NamespaceKind::Text {
        return Ok(None);
    }
    if name.local.as_slice() == b"sequence" {
        let mut seq_name = None;
        for attribute in element.attributes() {
            let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
            let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
            if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"name" {
                seq_name = Some(decode_attribute(&attribute)?);
            }
        }
        return Ok(match seq_name {
            Some(name)
                if !name.is_empty() && name.len() <= 255 && name.chars().all(is_xml_text_char) =>
            {
                Some(FieldKind::Seq { name })
            }
            _ => None,
        });
    }
    if name.local.as_slice() != b"bookmark-ref" {
        return Ok(None);
    }
    let mut ref_name = None;
    let mut page = false;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text {
            match local.as_ref() {
                b"ref-name" => ref_name = Some(decode_attribute(&attribute)?),
                b"reference-format" => page = decode_attribute(&attribute)? == "page",
                _ => {}
            }
        }
    }
    match ref_name {
        Some(bookmark)
            if !bookmark.is_empty()
                && bookmark.len() <= 255
                && bookmark.chars().all(is_xml_text_char) =>
        {
            Ok(Some(if page {
                FieldKind::PageRef { bookmark }
            } else {
                FieldKind::Ref { bookmark }
            }))
        }
        _ => Ok(None),
    }
}

fn is_xml_text_char(character: char) -> bool {
    matches!(
        character as u32,
        0x09 | 0x0a | 0x0d | 0x20..=0xd7ff | 0xe000..=0xfffd | 0x10000..=0x10ffff
    )
}

fn skip_active_subtree(
    reader: &mut NsReader<&[u8]>,
    limits: OdfImportLimits,
    base_depth: usize,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    cancellation: &CancellationToken,
) -> Result<(), OdfError> {
    let mut buffer = Vec::new();
    let mut sub_depth: usize = 0;
    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof | Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce(
                    "odf_content_xml_depth",
                    base_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    limits.max_xml_depth,
                )?;
            }
            Event::Empty(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
            }
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                sub_depth -= 1;
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok(())
}

const fn namespace_label(namespace: NamespaceKind) -> &'static str {
    match namespace {
        NamespaceKind::Office => "office",
        NamespaceKind::Text => "text",
        NamespaceKind::Script => "script",
        NamespaceKind::Xlink => "xlink",
        NamespaceKind::Style => "style",
        NamespaceKind::Fo => "fo",
        NamespaceKind::Table => "table",
        NamespaceKind::Draw => "draw",
        NamespaceKind::Svg => "svg",
        NamespaceKind::Dc => "dc",
        NamespaceKind::Form => "form",
        NamespaceKind::Foreign => "foreign",
    }
}

fn feature(kind: &str, name: &ResolvedName) -> String {
    format!(
        "odf.{kind}.{}.{}",
        namespace_label(name.namespace),
        String::from_utf8_lossy(&name.local)
    )
}

fn attribute_feature(
    reader: &NsReader<&[u8]>,
    attribute: &quick_xml::events::attributes::Attribute<'_>,
) -> String {
    let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
    feature(
        "attribute",
        &ResolvedName {
            namespace: namespace_kind(&namespace),
            local: local.as_ref().to_vec(),
        },
    )
}

fn is_namespace_declaration(attribute: &quick_xml::events::attributes::Attribute<'_>) -> bool {
    let key = attribute.key.as_ref();
    key == b"xmlns" || key.starts_with(b"xmlns:")
}
