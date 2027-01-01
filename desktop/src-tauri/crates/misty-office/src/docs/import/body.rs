use std::collections::{BTreeMap, BTreeSet};

use crate::docs::model::v1::DrawingHyperlink;
use crate::docs::model::v1::FieldUpdateState;
use crate::docs::model::v1::NumberFormat;
use crate::docs::model::v1::ShapeStyleRef;
use crate::docs::model::v1::TextBoxVerticalText;
use crate::docs::model::v1::Watermark;
use crate::docs::model::v1::WrapSide;
use crate::docs::model::v1::{
    AdjustHandle, ConnectionSite, CustomGeometry, GeometryPoint, GeometryRect, GeometryValue,
    MAX_SHAPE_CONNECTIONS, MAX_SHAPE_GUIDES, MAX_SHAPE_HANDLES, MAX_SHAPE_PATHS, PathFill,
};
use crate::docs::model::v1::{
    Alignment, AltChunk, AltChunkProperties, AnchorHorizontal, AnchorVertical, AnchoredDrawing,
    BlockNode, BlockSdt, Bookmark, BookmarkEnd, BookmarkId, BookmarkStart, BorderEdge, Break,
    BreakKind, CellMergeAnnotation, CellMergeRevision, CellVerticalAlignment, CnfStyle,
    ColorScheme, ColumnDef, Comment, CommentId, CommentRangeEnd, CommentRangeStart,
    CommentReference, CropRect, DashStyle, DefinitionMap, DocGrid, DocGridType, Drawing,
    DrawingAnchor, EmbeddedKind, EmbeddedObject, EmbeddedPart, Extent, ExternalTarget, Field,
    FieldKind, Fill, FormCheckBox, FormCheckBoxSize, FormDropDown, FormFieldData, FormFieldKind,
    FormTextInput, FormTextType, GradientKind, GradientStop, GridColumn, GroupChild, GroupPicture,
    GroupShape, GroupTextBox, GroupTransform, HR_FULL_WIDTH_PERMILLE, HeaderFooterId,
    HeaderFooterKind, HeaderFooterRef, HeightRule, HorizontalAlign, HorizontalAnchor,
    HorizontalPosition, HorizontalRule, HorizontalRuleAlign, Hyperlink, HyperlinkTarget,
    InlineNode, InlineSdt, InternalTarget, LineEnd, LineEndKind, LineEndSize, LineNumberRestart,
    LineNumbering, MAX_DESCR_BYTES, MAX_EMU, MAX_FIELD_INSTRUCTION_BYTES, MAX_FORM_FIELD_ENTRIES,
    MAX_FORM_FIELD_STRING_BYTES, MAX_MATH_BYTES, MAX_REVISION_DEPTH, MAX_SDT_DEPTH,
    MAX_SHAPE_ADJUSTMENTS, MAX_SHAPE_FORMULA_BYTES, MAX_SHAPE_GUIDE_NAME_BYTES,
    MAX_SHAPE_PRESET_BYTES, MAX_TEXTBOX_DEPTH, MarkRevision, MarkRevisionKind, Math,
    MathExpression, MediaId, MoveKind, MoveRangeEnd, MoveRangeStart, NoBreakHyphen, NoteId,
    NoteKind, NoteNumberMark, NoteNumberRestart, NotePosition, NoteProperties, NoteReference,
    OPACITY_FULL, PageBorderDisplay, PageBorderOffset, PageBorders, PageMargins, PageNumbering,
    PageOrientation, PageSize, PageVerticalAlignment, PaperSource, Paragraph, ParagraphProperties,
    PointEmu, PositionalTab, PositionalTabAlignment, PositionalTabLeader, PositionalTabRelativeTo,
    PropChange, Revision, RevisionKind, RgbColor, Rgba, Run, RunProperties, SchemeColor,
    SdtCheckbox, SdtCheckboxSymbol, SdtControlData, SdtControlKind, SdtDataBinding, SdtDate,
    SdtListItem, SdtLock, SdtProperties, SectionBoundary, SectionColumns, SectionId, SectionType,
    Shading, ShapeAdjustment, ShapeGeometry, ShapeStroke, SoftHyphen, StyleKind, Symbol, Tab,
    TableAnchor, TableCellProperties, TableFloatPosition, TableLayout, TableOverlap,
    TableProperties, TableRowProperties, TableXAlign, TableYAlign, TextBox, TextBoxAutoFit,
    TextBoxBodyProperties, TextBoxHorizontalOverflow, TextBoxInsets, TextBoxVerticalAnchor,
    TextBoxVerticalOverflow, TextDirection, VerticalAlign, VerticalAnchor, VerticalMerge,
    VerticalPosition, WordprocessingGroup, WrapDistances, WrapMode,
};
use crate::docs::model::v1::{FieldRange, FieldRangeEnd, FieldRangeId, FieldRangeStart};
use crate::docs::model::v1::{LegacyVml, legacy_vml_fingerprint};
use crate::docs::model::v1::{LockElement, LockFlags, ObjectLocks};
use crate::docs::model::v1::{MAX_OBJECT_NAME_BYTES, ObjectName};
use crate::docs::model::v1::{MAX_SHAPE_PATH_COMMANDS, ShapePath, ShapePathCommand};
use crate::docs::model::v1::{SHADOW_FULL_TURN, ShadowAlignment, ShapeShadow};
use crate::docs::model::{IdGenerator, NodeId};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, Writer};

use crate::docs::import::config::ImportConfig;
use crate::docs::import::error::ImportError;
use crate::docs::import::numbering::Numbering;
use crate::docs::import::properties::parse_border_edge;
use crate::docs::import::properties::twips_attr;
use crate::docs::import::properties::{MAX_TAB_STOPS, tab_stop_from};
use crate::docs::import::properties::{
    apply_paragraph_property, apply_run_property, attribute_value, break_kind, is_true, parse_rgb,
    parse_shading, parse_table_width, symbol_glyph,
};
use crate::docs::import::report::Reporter;
use crate::docs::import::styles::Styles;
use crate::docs::import::tables::{TableStack, last_paragraph_mut};
use crate::docs::import::vml::{
    VmlColor, VmlDrawing, VmlFill, VmlGradientKind, VmlHorizontalAlign, VmlHr, VmlHrAlign,
    VmlPosition, VmlRelFrame, VmlShapeKind, VmlStroke, VmlTextAnchor, VmlVerticalAlign, VmlWrap,
    VmlWrapMode,
};
use crate::docs::import::vml::{VmlPict, VmlShapetypes, VmlWrapSide, parse_vml};
use crate::docs::import::watermark::{WatermarkLoss, recognise as recognise_watermark};

#[allow(clippy::large_enum_variant)]
enum Segment {
    Run {
        properties: RunProperties,
        text: String,
    },
    Tab,
    Break(BreakKind),
    Drawing {
        media: MediaId,
        extent: Option<Extent>,
        descr: Option<String>,
        hyperlink: Option<DrawingHyperlink>,
        crop: Option<CropRect>,
        opacity: Option<u32>,
        border: Option<ShapeStroke>,
        flip_h: bool,
        flip_v: bool,
        rotation: Option<i32>,
        name: Option<ObjectName>,
    },
    EmbeddedObject {
        kind: EmbeddedKind,
        part: EmbeddedPart,
        extra_parts: Vec<EmbeddedPart>,
        preview: Option<MediaId>,
        extent: Extent,
        prog_id: Option<String>,
        name: Option<ObjectName>,
        anchor: Option<DrawingAnchor>,
        relative_height: Option<u32>,
    },
    Hyperlink {
        target: HyperlinkTarget,
        tooltip: Option<String>,
        history: bool,
        children: Vec<Segment>,
    },
    Field {
        instruction: String,
        children: Vec<Segment>,
        form: Option<FormFieldData>,
        update: FieldUpdateState,
    },
    TextBox(TextBox),
    Group(WordprocessingGroup),
    Vml {
        retained: Option<Box<RetainedVml>>,
        segments: Vec<Segment>,
    },
    NoteReference {
        kind: NoteKind,
        note: NoteId,
    },
    NoteNumberMark {
        kind: NoteKind,
        properties: RunProperties,
    },
    CommentReference {
        comment: CommentId,
    },
    CommentRangeStart {
        comment: CommentId,
    },
    CommentRangeEnd {
        comment: CommentId,
    },
    Revision {
        kind: RevisionKind,
        author: Option<String>,
        date: Option<String>,
        revision_id: Option<String>,
        children: Vec<Segment>,
    },
    BookmarkStart {
        bookmark: BookmarkId,
    },
    BookmarkEnd {
        bookmark: BookmarkId,
    },
    FieldRangeStart {
        field: FieldRangeId,
    },
    FieldRangeEnd {
        field: FieldRangeId,
    },
    MoveRangeStart {
        kind: MoveKind,
        move_id: String,
        name: String,
        author: Option<String>,
        date: Option<String>,
    },
    MoveRangeEnd {
        kind: MoveKind,
        move_id: String,
    },
    Sdt {
        properties: SdtProperties,
        children: Vec<Segment>,
    },
    Math {
        omml: String,
        text: String,
        expression: Option<MathExpression>,
    },
    Symbol {
        font: String,
        char: u32,
        properties: RunProperties,
    },
    HorizontalRule {
        align: HorizontalRuleAlign,
        width_permille: u16,
        thickness_emu: i64,
        color: Rgba,
    },
    NoBreakHyphen,
    SoftHyphen,
    PositionalTab {
        alignment: PositionalTabAlignment,
        relative_to: PositionalTabRelativeTo,
        leader: PositionalTabLeader,
    },
    AnchoredDrawing {
        media: MediaId,
        extent: Extent,
        anchor: DrawingAnchor,
        descr: Option<String>,
        hyperlink: Option<DrawingHyperlink>,
        relative_height: Option<u32>,
        crop: Option<CropRect>,
        opacity: Option<u32>,
        border: Option<ShapeStroke>,
        flip_h: bool,
        flip_v: bool,
        rotation: Option<i32>,
        name: Option<ObjectName>,
    },
}

const ZERO_EXTENT: Extent = Extent {
    width_emu: 0,
    height_emu: 0,
};

#[derive(Clone, Copy)]
enum AnchorAxis {
    Horizontal,
    Vertical,
}

#[derive(Default)]
struct PendingAnchor {
    behind_doc: bool,
    disallow_overlap: bool,
    relative_height: Option<u32>,
    h_relative: Option<HorizontalAnchor>,
    h_position: Option<HorizontalPosition>,
    v_relative: Option<VerticalAnchor>,
    v_position: Option<VerticalPosition>,
    wrap: Option<WrapMode>,
    wrap_text: Option<WrapSide>,
    wrap_distances: WrapDistances,
    wrap_polygon: Option<Vec<PointEmu>>,
    in_wrap_polygon: bool,
    descr: Option<String>,
    hyperlink: Option<DrawingHyperlink>,
    capture_axis: Option<AnchorAxis>,
    capture_is_offset: bool,
    capture_buffer: String,
}

impl PendingAnchor {
    fn resolve(&self) -> DrawingAnchor {
        DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: self.h_relative.unwrap_or(HorizontalAnchor::Column),
                position: self.h_position.unwrap_or(HorizontalPosition::Offset(0)),
            },
            vertical: AnchorVertical {
                relative_from: self.v_relative.unwrap_or(VerticalAnchor::Paragraph),
                position: self.v_position.unwrap_or(VerticalPosition::Offset(0)),
            },
            wrap: self.wrap.unwrap_or(WrapMode::None),
            wrap_text: self.wrap_text,
            wrap_distances: self.wrap_distances,
            wrap_polygon: self.wrap_polygon.clone(),
            behind_doc: self.behind_doc,
            allow_overlap: !self.disallow_overlap,
        }
    }
}

struct GroupBuilder {
    id: NodeId,
    anchor: Option<(DrawingAnchor, Extent, Option<u32>)>,
    transform: GroupTransform,
    children: Vec<GroupChild>,
    object_name: ObjectName,
}

struct ShapeBuilder {
    id: NodeId,
    is_picture: bool,
    offset: PointEmu,
    extent: Extent,
    geometry: ShapeGeometry,
    preset: Option<String>,
    adjustments: Vec<ShapeAdjustment>,
    path: Option<CustomGeometry>,
    in_adjustment_list: bool,
    fill: Option<Fill>,
    stroke: Option<ShapeStroke>,
    shadow: Option<ShapeShadow>,
    embed: Option<String>,
    descr: Option<String>,
    object_name: ObjectName,
    hyperlink: Option<DrawingHyperlink>,
    srcrect: Option<CropRect>,
    opacity: Option<u32>,
    textbox_blocks: Option<Vec<BlockNode>>,
    body_properties: TextBoxBodyProperties,
    flip_h: bool,
    flip_v: bool,
    rotation: Option<i32>,
}

fn typed_preset_geometry(token: &str) -> Option<ShapeGeometry> {
    ShapeGeometry::from_preset_token(token)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum GeometryList {
    #[default]
    None,
    Adjust,
    Guide,
    Handle,
    Connection,
    Path,
}

#[derive(Default)]
struct CustomGeometryBuilder {
    adjustments: Vec<ShapeAdjustment>,
    geometry: CustomGeometry,
    list: GeometryList,
    pending: Option<PathVertexKind>,
    pending_points: Vec<GeometryPoint>,
    awaiting_pos: bool,
    commands: usize,
    unsupported: bool,
}

impl CustomGeometryBuilder {
    fn push(&mut self, command: ShapePathCommand) {
        let Some(path) = self.geometry.paths.last_mut() else {
            self.unsupported = true;
            return;
        };
        if self.commands >= MAX_SHAPE_PATH_COMMANDS {
            self.unsupported = true;
            return;
        }
        self.commands += 1;
        path.commands.push(command);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PathVertexKind {
    Move,
    Line,
    Cubic,
    Quad,
}

impl PathVertexKind {
    fn arity(self) -> usize {
        match self {
            Self::Move | Self::Line => 1,
            Self::Quad => 2,
            Self::Cubic => 3,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum XfrmTarget {
    None,
    Group,
    Shape,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ColorDest {
    Fill,
    Stroke,
    PictureBorder,
    StyleRefFill,
    StyleRefLine,
    Shadow,
}

struct PendingColor {
    dest: ColorDest,
    base: [u8; 4],
    lum_mod: Option<f32>,
    lum_off: Option<f32>,
    tint: Option<f32>,
    shade: Option<f32>,
    alpha: Option<f32>,
    stroke_width_emu: i64,
}

#[derive(Clone, Debug)]
pub(crate) struct EmbeddedRel {
    pub relationship_type: String,
    pub part_name: String,
}

#[derive(Default)]
struct PendingGraphic {
    uri: Option<String>,
    chart_rid: Option<String>,
    diagram_dm: Option<String>,
    diagram_lo: Option<String>,
    diagram_qs: Option<String>,
    diagram_cs: Option<String>,
}

impl PendingGraphic {
    fn declares(&self, uri: &str) -> bool {
        self.uri.as_deref().is_none_or(|declared| declared == uri)
    }
}

const GRAPHIC_DATA_CHART_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const GRAPHIC_DATA_DIAGRAM_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";

#[derive(Default)]
struct PendingObject {
    object_rid: Option<String>,
    prog_id: Option<String>,
    preview_rid: Option<String>,
    extent: Option<Extent>,
}

struct PendingAltChunk {
    part: EmbeddedPart,
    properties: AltChunkProperties,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WrapperKind {
    Hyperlink,
    Field,
    Revision,
    Sdt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SdtScope {
    Inline,
    Block,
    Passthrough,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FrameKind {
    TextBox,
    BlockSdt,
}

struct SdtAccumulator {
    properties: SdtProperties,
    segments: Vec<Segment>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EdgeScope {
    None,
    Borders,
    Margins,
    ParagraphBorders,
    PageBorders,
}

struct RevisionAccumulator {
    kind: RevisionKind,
    author: Option<String>,
    date: Option<String>,
    revision_id: Option<String>,
    segments: Vec<Segment>,
}

struct PropChangeMeta {
    author: Option<String>,
    date: Option<String>,
    revision_id: Option<String>,
}

impl PropChangeMeta {
    fn from_element(element: &BytesStart<'_>) -> Self {
        Self {
            author: attribute_value(element, b"author")
                .filter(|value| !value.is_empty() && value.len() <= 255),
            date: attribute_value(element, b"date")
                .filter(|value| !value.is_empty() && value.len() <= 64),
            revision_id: attribute_value(element, b"id")
                .filter(|value| !value.is_empty() && value.len() <= 64),
        }
    }

    fn into_change<P>(self, prior: P) -> PropChange<P> {
        PropChange {
            author: self.author,
            date: self.date,
            revision_id: self.revision_id,
            editor_group: None,
            prior: Box::new(prior),
        }
    }
}

enum PropChangeCapture {
    Run {
        meta: PropChangeMeta,
        saved: RunProperties,
        mark: bool,
    },
    Paragraph {
        meta: PropChangeMeta,
        saved: ParagraphProperties,
    },
    Table {
        meta: PropChangeMeta,
        saved: TableProperties,
    },
    Row {
        meta: PropChangeMeta,
        saved: TableRowProperties,
    },
    Cell {
        meta: PropChangeMeta,
        saved: TableCellProperties,
    },
    Grid {
        meta: PropChangeMeta,
        saved: Vec<GridColumn>,
    },
}

#[derive(Default)]
struct CommentMeta {
    author: Option<String>,
    date: Option<String>,
    initials: Option<String>,
}

struct AltFrame {
    selected: bool,
    saw_branch: bool,
}

struct NamespaceDeclaration {
    depth: u64,
    prefix: Vec<u8>,
    uri: Vec<u8>,
}

const MAX_TRACKED_NAMESPACES: usize = 512;

const SUPPORTED_MCE_NAMESPACES: &[&[u8]] = &[
    b"http://schemas.openxmlformats.org/wordprocessingml/2006/main",
    b"http://schemas.openxmlformats.org/drawingml/2006/main",
    b"http://schemas.openxmlformats.org/drawingml/2006/picture",
    b"http://schemas.openxmlformats.org/drawingml/2006/chart",
    b"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
    b"http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    b"http://schemas.openxmlformats.org/officeDocument/2006/math",
    b"urn:schemas-microsoft-com:vml",
    b"urn:schemas-microsoft-com:office:office",
    b"urn:schemas-microsoft-com:office:word",
    b"http://schemas.microsoft.com/office/word/2006/wordml",
    b"http://schemas.microsoft.com/office/word/2010/wordml",
    b"http://schemas.microsoft.com/office/word/2012/wordml",
    b"http://schemas.microsoft.com/office/word/2015/wordml/symex",
    b"http://schemas.microsoft.com/office/word/2016/wordml/cid",
    b"http://schemas.microsoft.com/office/word/2018/wordml",
    b"http://schemas.microsoft.com/office/word/2018/wordml/cex",
    b"http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing",
    b"http://schemas.microsoft.com/office/word/2010/wordprocessingShape",
    b"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup",
];

fn is_supported_mce_namespace(uri: &[u8]) -> bool {
    SUPPORTED_MCE_NAMESPACES.contains(&uri)
}

struct ContentFrame {
    kind: FrameKind,
    node_id: NodeId,
    sdt_properties: SdtProperties,
    depth: u32,
    paragraph_open: bool,
    paragraph_id: Option<NodeId>,
    paragraph_properties: ParagraphProperties,
    ppr_depth: u32,
    numpr_depth: u32,
    pending_num_id: Option<String>,
    pending_ilvl: u8,
    run_open: bool,
    run_properties: RunProperties,
    rpr_depth: u32,
    in_text: bool,
    text_buffer: String,
    drawing_depth: u32,
    blipfill_depth: u32,
    pending_embed: Option<String>,
    pending_extent: Option<Extent>,
    pending_srcrect: Option<CropRect>,
    pending_opacity: Option<u32>,
    pending_inline_descr: Option<String>,
    pending_object_name: Option<ObjectName>,
    pending_flip_h: bool,
    pending_flip_v: bool,
    pending_rotation: Option<i32>,
    drawing_extra: bool,
    drawing_emitted_text_box: bool,
    pict_depth: u32,
    pending_vml_names: Vec<Vec<u8>>,
    pending_graphic: PendingGraphic,
    pending_anchor: Option<PendingAnchor>,
    object_depth: u32,
    pending_object: PendingObject,
    group_stack: Vec<GroupBuilder>,
    pending_shape: Option<ShapeBuilder>,
    pending_group: Option<WordprocessingGroup>,
    pending_alt_chunk: Option<PendingAltChunk>,
    hyperlink: Option<HyperlinkAccumulator>,
    hyperlink_depth: u32,
    field: Option<FieldAccumulator>,
    field_depth: u32,
    open_field_range: Option<(FieldRangeId, bool)>,
    in_instr: bool,
    instr_buffer: String,
    ruby_annotation_depth: u32,
    revisions: Vec<RevisionAccumulator>,
    suppressed_revision_depth: u32,
    wrapper_order: Vec<WrapperKind>,
    tables: TableStack,
    tcpr_depth: u32,
    tblpr_depth: u32,
    trpr_depth: u32,
    pr_change_depth: u32,
    edge_scope: EdgeScope,
    in_tabs: bool,
    mark_rpr_depth: u32,
    mark_rpr_seen: bool,
    mark_run_properties: RunProperties,
    suppressed_tbl_depth: u32,
    sdts: Vec<SdtAccumulator>,
    sdt_scopes: Vec<SdtScope>,
    pending_block_sdt_props: Vec<SdtProperties>,
    sdt_prop_depth: u32,
    segments: Vec<Segment>,
    blocks: Vec<BlockNode>,
}

struct HyperlinkAccumulator {
    target: HyperlinkTarget,
    tooltip: Option<String>,
    history: bool,
    segments: Vec<Segment>,
}

struct FieldAccumulator {
    instruction: String,
    simple: bool,
    in_result: bool,
    segments: Vec<Segment>,
    form: Option<FormFieldBuilder>,
    update: FieldUpdateState,
}

#[derive(Default)]
struct FormFieldBuilder {
    name: Option<String>,
    enabled: Option<bool>,
    calc_on_exit: Option<bool>,
    help_text: Option<String>,
    status_text: Option<String>,
    entry_macro: Option<String>,
    exit_macro: Option<String>,
    kind: Option<FormFieldKind>,
}

#[derive(Default)]
struct SectionAccumulator {
    page_width: Option<i32>,
    page_height: Option<i32>,
    margin_top: Option<i32>,
    margin_bottom: Option<i32>,
    margin_start: Option<i32>,
    margin_end: Option<i32>,
    margin_header: Option<i32>,
    margin_footer: Option<i32>,
    margin_gutter: Option<i32>,
    columns: Option<u16>,
    column_space: Option<i32>,
    column_separator: Option<bool>,
    column_equal_width: Option<bool>,
    column_defs: Vec<ColumnDef>,
    section_type: Option<SectionType>,
    title_page: Option<bool>,
    vertical_alignment: Option<PageVerticalAlignment>,
    page_number_format: Option<NumberFormat>,
    page_number_start: Option<i32>,
    doc_grid_type: Option<DocGridType>,
    doc_grid_line_pitch: Option<i32>,
    doc_grid_char_space: Option<i32>,
    headers: Vec<HeaderFooterRef>,
    footers: Vec<HeaderFooterRef>,
    orientation: Option<PageOrientation>,
    paper_first: Option<i32>,
    paper_other: Option<i32>,
    page_border_display: Option<PageBorderDisplay>,
    page_border_offset: Option<PageBorderOffset>,
    page_border_top: Option<BorderEdge>,
    page_border_bottom: Option<BorderEdge>,
    page_border_start: Option<BorderEdge>,
    page_border_end: Option<BorderEdge>,
    line_count_by: Option<i32>,
    line_start: Option<i32>,
    line_distance: Option<i32>,
    line_restart: Option<LineNumberRestart>,
    footnote_props: NoteProperties,
    endnote_props: NoteProperties,
    text_direction: Option<TextDirection>,
    bidi: bool,
    section_change: Option<PropChange<SectionBoundary>>,
    form_protection: Option<bool>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SectionNoteScope {
    Footnote,
    Endnote,
}

struct BodyParser<'a> {
    role: crate::docs::import::recovery::PartRole,
    ids: &'a mut IdGenerator,
    styles: &'a Styles,
    numbering: &'a Numbering,
    reporter: &'a mut Reporter,
    config: ImportConfig,
    media_index: &'a BTreeMap<String, MediaId>,
    hyperlink_rels: &'a BTreeMap<String, String>,
    embedded_index: &'a BTreeMap<String, EmbeddedRel>,
    embedded_part_names: BTreeSet<String>,
    elements: u64,
    depth: u64,
    text_bytes: usize,
    in_document: bool,
    in_body: bool,
    page_background: Option<RgbColor>,
    paragraph_open: bool,
    paragraph_id: Option<NodeId>,
    paragraph_properties: ParagraphProperties,
    ppr_depth: u32,
    numpr_depth: u32,
    pending_num_id: Option<String>,
    pending_ilvl: u8,
    run_open: bool,
    run_properties: RunProperties,
    rpr_depth: u32,
    text_fill_open: bool,
    in_text: bool,
    text_buffer: String,
    drawing_depth: u32,
    blipfill_depth: u32,
    pending_embed: Option<String>,
    pending_extent: Option<Extent>,
    pending_srcrect: Option<CropRect>,
    pending_opacity: Option<u32>,
    pending_inline_descr: Option<String>,
    pending_object_name: Option<ObjectName>,
    pending_inline_hyperlink: Option<DrawingHyperlink>,
    nvpr_depth: u32,
    pending_flip_h: bool,
    pending_flip_v: bool,
    pending_rotation: Option<i32>,
    drawing_extra: bool,
    drawing_emitted_text_box: bool,
    pict_depth: u32,
    vml_capture: Option<Writer<Vec<u8>>>,
    vml_capture_depth: u32,
    pending_pict_xml: Option<String>,
    pending_vml_textboxes: Vec<(NodeId, Vec<BlockNode>)>,
    pending_vml_names: Vec<Vec<u8>>,
    vml_shapetype_depth: u32,
    vml_shapetypes: VmlShapetypes,
    pending_graphic: PendingGraphic,
    pending_anchor: Option<PendingAnchor>,
    object_depth: u32,
    pending_object: PendingObject,
    group_stack: Vec<GroupBuilder>,
    pending_shape: Option<ShapeBuilder>,
    pending_group: Option<WordprocessingGroup>,
    cust_geom: Option<CustomGeometryBuilder>,
    xfrm_target: XfrmTarget,
    ln_depth: u32,
    style_ref_depth: u32,
    effect_depth: u32,
    in_outer_shadow: bool,
    pending_shadow: Option<ShapeShadow>,
    style_ref_dest: Option<ColorDest>,
    pending_style_ref: Option<ShapeStyleRef>,
    relative_size_pct: Option<String>,
    ln_width_emu: i64,
    ln_dash: Option<DashStyle>,
    ln_head_end: Option<LineEnd>,
    ln_tail_end: Option<LineEnd>,
    in_grad_fill: bool,
    grad_stops: Vec<GradientStop>,
    grad_stop_position: Option<i32>,
    grad_kind: Option<GradientKind>,
    capturing_picture_border: bool,
    picture_border_color: Option<Rgba>,
    pending_picture_border: Option<ShapeStroke>,
    pending_color: Option<PendingColor>,
    palette: [[u8; 4]; 12],
    pending_alt_chunk: Option<PendingAltChunk>,
    hyperlink: Option<HyperlinkAccumulator>,
    hyperlink_depth: u32,
    field: Option<FieldAccumulator>,
    field_depth: u32,
    open_field_range: Option<(FieldRangeId, bool)>,
    in_ffdata: bool,
    in_instr: bool,
    instr_buffer: String,
    ruby_annotation_depth: u32,
    revisions: Vec<RevisionAccumulator>,
    suppressed_revision_depth: u32,
    wrapper_order: Vec<WrapperKind>,
    tables: TableStack,
    tcpr_depth: u32,
    tblpr_depth: u32,
    trpr_depth: u32,
    pr_change_depth: u32,
    prop_change: Vec<PropChangeCapture>,
    edge_scope: EdgeScope,
    section_note_scope: Option<SectionNoteScope>,
    in_tabs: bool,
    mark_rpr_depth: u32,
    mark_rpr_seen: bool,
    mark_run_properties: RunProperties,
    suppressed_tbl_depth: u32,
    sdts: Vec<SdtAccumulator>,
    sdt_scopes: Vec<SdtScope>,
    pending_block_sdt_props: Vec<SdtProperties>,
    sdt_prop_depth: u32,
    in_sdt_end_pr: bool,
    sdt_rpr_depth: u32,
    sdt_run_properties: RunProperties,
    sdt_depth: u32,
    open_textboxes: u32,
    segments: Vec<Segment>,
    blocks: Vec<BlockNode>,
    frames: Vec<ContentFrame>,
    mc_skip_depth: u32,
    alt_stack: Vec<AltFrame>,
    namespaces: Vec<NamespaceDeclaration>,
    section: Option<SectionAccumulator>,
    sections: Vec<SectionBoundary>,
    section_change_meta: Option<PropChangeMeta>,
    saved_section: Option<SectionAccumulator>,
    prior_section: Option<SectionBoundary>,
    footnote_ids: &'a BTreeMap<String, NoteId>,
    endnote_ids: &'a BTreeMap<String, NoteId>,
    note_container: Option<&'static [u8]>,
    current_note: Option<(String, NodeId, CommentMeta)>,
    skip_note: bool,
    skip_note_customised: bool,
    notes: Vec<(String, NodeId, CommentMeta, Vec<BlockNode>)>,
    hf_root: Option<&'static [u8]>,
    watermark: Option<Watermark>,
    header_ids: &'a BTreeMap<String, HeaderFooterId>,
    footer_ids: &'a BTreeMap<String, HeaderFooterId>,
    comment_ids: &'a BTreeMap<String, CommentId>,
    parsed_defs: &'a mut ParsedDefinitions,
    bookmark_ids: BTreeMap<String, BookmarkId>,
    pending_bookmark_ends: Vec<BookmarkId>,
    math_depth: u32,
    math_writer: Option<Writer<Vec<u8>>>,
    math_text: String,
    math_in_t: bool,
}

pub(crate) struct ParseInputs<'a> {
    pub styles: &'a Styles,
    pub numbering: &'a Numbering,
    pub media_index: &'a BTreeMap<String, MediaId>,
    pub hyperlink_rels: &'a BTreeMap<String, String>,
    pub embedded_index: &'a BTreeMap<String, EmbeddedRel>,
    pub footnote_ids: &'a BTreeMap<String, NoteId>,
    pub endnote_ids: &'a BTreeMap<String, NoteId>,
    pub header_ids: &'a BTreeMap<String, HeaderFooterId>,
    pub footer_ids: &'a BTreeMap<String, HeaderFooterId>,
    pub comment_ids: &'a BTreeMap<String, CommentId>,
    pub color_scheme: Option<&'a ColorScheme>,
}

impl<'a> BodyParser<'a> {
    fn build(
        ids: &'a mut IdGenerator,
        reporter: &'a mut Reporter,
        inputs: &ParseInputs<'a>,
        parsed_defs: &'a mut ParsedDefinitions,
        note_container: Option<&'static [u8]>,
        role: crate::docs::import::recovery::PartRole,
        config: ImportConfig,
    ) -> Self {
        let palette = inputs.color_scheme.map(resolve_palette).unwrap_or_default();
        BodyParser {
            role,
            ids,
            styles: inputs.styles,
            numbering: inputs.numbering,
            reporter,
            config,
            media_index: inputs.media_index,
            hyperlink_rels: inputs.hyperlink_rels,
            embedded_index: inputs.embedded_index,
            embedded_part_names: BTreeSet::new(),
            elements: 0,
            depth: 0,
            text_bytes: 0,
            in_document: false,
            in_body: false,
            page_background: None,
            paragraph_open: false,
            paragraph_id: None,
            paragraph_properties: ParagraphProperties::default(),
            ppr_depth: 0,
            numpr_depth: 0,
            pending_num_id: None,
            pending_ilvl: 0,
            run_open: false,
            run_properties: RunProperties::default(),
            rpr_depth: 0,
            text_fill_open: false,
            in_text: false,
            text_buffer: String::new(),
            drawing_depth: 0,
            blipfill_depth: 0,
            pending_embed: None,
            pending_extent: None,
            pending_srcrect: None,
            pending_opacity: None,
            pending_inline_descr: None,
            pending_object_name: None,
            pending_inline_hyperlink: None,
            nvpr_depth: 0,
            pending_flip_h: false,
            pending_flip_v: false,
            pending_rotation: None,
            drawing_extra: false,
            drawing_emitted_text_box: false,
            pict_depth: 0,
            vml_capture: None,
            vml_capture_depth: 0,
            pending_pict_xml: None,
            pending_vml_textboxes: Vec::new(),
            pending_vml_names: Vec::new(),
            vml_shapetype_depth: 0,
            vml_shapetypes: VmlShapetypes::default(),
            pending_graphic: PendingGraphic::default(),
            pending_anchor: None,
            object_depth: 0,
            pending_object: PendingObject::default(),
            group_stack: Vec::new(),
            pending_shape: None,
            pending_group: None,
            cust_geom: None,
            xfrm_target: XfrmTarget::None,
            ln_depth: 0,
            ln_width_emu: 0,
            capturing_picture_border: false,
            grad_kind: None,
            grad_stop_position: None,
            grad_stops: Vec::new(),
            in_grad_fill: false,
            ln_dash: None,
            ln_head_end: None,
            ln_tail_end: None,
            pending_picture_border: None,
            picture_border_color: None,
            style_ref_depth: 0,
            effect_depth: 0,
            in_outer_shadow: false,
            pending_shadow: None,
            style_ref_dest: None,
            pending_style_ref: None,
            relative_size_pct: None,
            pending_color: None,
            palette,
            pending_alt_chunk: None,
            hyperlink: None,
            hyperlink_depth: 0,
            field: None,
            field_depth: 0,
            open_field_range: None,
            in_ffdata: false,
            in_instr: false,
            instr_buffer: String::new(),
            ruby_annotation_depth: 0,
            revisions: Vec::new(),
            suppressed_revision_depth: 0,
            wrapper_order: Vec::new(),
            tables: TableStack::default(),
            tcpr_depth: 0,
            tblpr_depth: 0,
            trpr_depth: 0,
            pr_change_depth: 0,
            prop_change: Vec::new(),
            edge_scope: EdgeScope::None,
            section_note_scope: None,
            in_tabs: false,
            mark_rpr_depth: 0,
            mark_rpr_seen: false,
            mark_run_properties: RunProperties::default(),
            suppressed_tbl_depth: 0,
            sdts: Vec::new(),
            sdt_scopes: Vec::new(),
            pending_block_sdt_props: Vec::new(),
            sdt_prop_depth: 0,
            in_sdt_end_pr: false,
            sdt_rpr_depth: 0,
            sdt_run_properties: RunProperties::default(),
            sdt_depth: 0,
            open_textboxes: 0,
            segments: Vec::new(),
            blocks: Vec::new(),
            frames: Vec::new(),
            mc_skip_depth: 0,
            alt_stack: Vec::new(),
            namespaces: Vec::new(),
            section: None,
            sections: Vec::new(),
            section_change_meta: None,
            saved_section: None,
            prior_section: None,
            footnote_ids: inputs.footnote_ids,
            endnote_ids: inputs.endnote_ids,
            note_container,
            current_note: None,
            skip_note: false,
            skip_note_customised: false,
            notes: Vec::new(),
            hf_root: None,
            watermark: None,
            header_ids: inputs.header_ids,
            footer_ids: inputs.footer_ids,
            comment_ids: inputs.comment_ids,
            parsed_defs,
            bookmark_ids: BTreeMap::new(),
            pending_bookmark_ends: Vec::new(),
            math_depth: 0,
            math_writer: None,
            math_text: String::new(),
            math_in_t: false,
        }
    }
}

pub(crate) struct ParsedDefinitions {
    pub bookmarks: DefinitionMap<BookmarkId, Bookmark>,
    pub field_ranges: DefinitionMap<FieldRangeId, FieldRange>,
    pub shape_styles: DefinitionMap<NodeId, ShapeStyleRef>,
    pub object_names: DefinitionMap<NodeId, ObjectName>,
    pub form_protection: DefinitionMap<SectionId, bool>,
    pub legacy_vml: DefinitionMap<NodeId, LegacyVml>,
}

impl ParsedDefinitions {
    pub fn new() -> Self {
        Self {
            bookmarks: DefinitionMap::default(),
            field_ranges: DefinitionMap::default(),
            shape_styles: DefinitionMap::default(),
            object_names: DefinitionMap::default(),
            form_protection: DefinitionMap::default(),
            legacy_vml: DefinitionMap::default(),
        }
    }
}

pub(crate) struct BodyParse {
    pub blocks: Vec<BlockNode>,
    pub sections: Vec<SectionBoundary>,
    pub embedded_part_names: BTreeSet<String>,
    pub page_background: Option<RgbColor>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn parse<'a>(
    xml: &[u8],
    ids: &'a mut IdGenerator,
    reporter: &'a mut Reporter,
    inputs: ParseInputs<'a>,
    parsed_defs: &'a mut ParsedDefinitions,
    config: ImportConfig,
) -> Result<BodyParse, ImportError> {
    let mut parser = BodyParser::build(
        ids,
        reporter,
        &inputs,
        parsed_defs,
        None,
        crate::docs::import::recovery::PartRole::MainDocument,
        config,
    );
    parser.run(xml)?;
    parser.finish_container()?;
    Ok(BodyParse {
        blocks: parser.blocks,
        sections: parser.sections,
        embedded_part_names: parser.embedded_part_names,
        page_background: parser.page_background,
    })
}

pub(crate) struct RunningPartInputs<'a> {
    pub styles: &'a Styles,
    pub numbering: &'a Numbering,
    pub color_scheme: Option<&'a ColorScheme>,
    pub media_index: &'a BTreeMap<String, MediaId>,
    pub hyperlink_rels: &'a BTreeMap<String, String>,
    pub embedded_index: &'a BTreeMap<String, EmbeddedRel>,
}

static NO_NOTE_IDS: BTreeMap<String, NoteId> = BTreeMap::new();
static NO_HEADER_FOOTER_IDS: BTreeMap<String, HeaderFooterId> = BTreeMap::new();
static NO_COMMENT_IDS: BTreeMap<String, CommentId> = BTreeMap::new();

impl<'a> RunningPartInputs<'a> {
    fn parse_inputs(&self) -> ParseInputs<'a> {
        ParseInputs {
            styles: self.styles,
            numbering: self.numbering,
            media_index: self.media_index,
            hyperlink_rels: self.hyperlink_rels,
            embedded_index: self.embedded_index,
            footnote_ids: &NO_NOTE_IDS,
            endnote_ids: &NO_NOTE_IDS,
            header_ids: &NO_HEADER_FOOTER_IDS,
            footer_ids: &NO_HEADER_FOOTER_IDS,
            comment_ids: &NO_COMMENT_IDS,
            color_scheme: self.color_scheme,
        }
    }
}

pub(crate) struct NotesParse {
    pub notes: Vec<(String, NoteId, Vec<BlockNode>)>,
    pub embedded_part_names: BTreeSet<String>,
}

pub(crate) fn parse_notes(
    xml: &[u8],
    ids: &mut IdGenerator,
    reporter: &mut Reporter,
    inputs: &RunningPartInputs<'_>,
    parsed_defs: &mut ParsedDefinitions,
    container: &'static [u8],
    config: ImportConfig,
) -> Result<NotesParse, ImportError> {
    let inputs = inputs.parse_inputs();
    let role = if container == b"endnote" {
        crate::docs::import::recovery::PartRole::Endnotes
    } else {
        crate::docs::import::recovery::PartRole::Footnotes
    };
    let mut parser = BodyParser::build(
        ids,
        reporter,
        &inputs,
        parsed_defs,
        Some(container),
        role,
        config,
    );
    parser.run(xml)?;
    while !parser.frames.is_empty() {
        parser.exit_frame()?;
    }
    parser.close_note()?;
    Ok(NotesParse {
        notes: parser
            .notes
            .into_iter()
            .map(|(source_id, node_id, _meta, blocks)| (source_id, NoteId::new(node_id), blocks))
            .collect(),
        embedded_part_names: parser.embedded_part_names,
    })
}

pub(crate) struct HeaderFooterParse {
    pub blocks: Vec<BlockNode>,
    pub watermark: Option<Watermark>,
    pub embedded_part_names: BTreeSet<String>,
}

pub(crate) fn parse_header_footer(
    xml: &[u8],
    ids: &mut IdGenerator,
    reporter: &mut Reporter,
    inputs: &RunningPartInputs<'_>,
    parsed_defs: &mut ParsedDefinitions,
    root: &'static [u8],
    config: ImportConfig,
) -> Result<HeaderFooterParse, ImportError> {
    let inputs = inputs.parse_inputs();
    let role = if root == b"ftr" {
        crate::docs::import::recovery::PartRole::Footer
    } else {
        crate::docs::import::recovery::PartRole::Header
    };
    let mut parser = BodyParser::build(ids, reporter, &inputs, parsed_defs, None, role, config);
    parser.hf_root = Some(root);
    parser.run(xml)?;
    parser.finish_container()?;
    Ok(HeaderFooterParse {
        blocks: parser.blocks,
        watermark: parser.watermark,
        embedded_part_names: parser.embedded_part_names,
    })
}

pub(crate) struct CommentsParse {
    pub comments: Vec<(String, CommentId, Comment)>,
    pub embedded_part_names: BTreeSet<String>,
}

pub(crate) fn parse_comments(
    xml: &[u8],
    ids: &mut IdGenerator,
    reporter: &mut Reporter,
    inputs: &RunningPartInputs<'_>,
    parsed_defs: &mut ParsedDefinitions,
    config: ImportConfig,
) -> Result<CommentsParse, ImportError> {
    let inputs = inputs.parse_inputs();
    let mut parser = BodyParser::build(
        ids,
        reporter,
        &inputs,
        parsed_defs,
        Some(b"comment"),
        crate::docs::import::recovery::PartRole::Comments,
        config,
    );
    parser.run(xml)?;
    while !parser.frames.is_empty() {
        parser.exit_frame()?;
    }
    parser.close_note()?;
    Ok(CommentsParse {
        comments: parser
            .notes
            .into_iter()
            .map(|(source_id, node_id, meta, blocks)| {
                (
                    source_id,
                    CommentId::new(node_id),
                    Comment {
                        blocks,
                        author: meta.author,
                        date: meta.date,
                        initials: meta.initials,
                        ..Comment::default()
                    },
                )
            })
            .collect(),
        embedded_part_names: parser.embedded_part_names,
    })
}

impl BodyParser<'_> {
    fn next_id(&mut self) -> Result<NodeId, ImportError> {
        self.ids
            .next_id()
            .map_err(|_| ImportError::LimitExceeded { limit: "node_ids" })
    }

    fn decode_bytes(&mut self, raw: &[u8]) -> Result<String, ImportError> {
        match core::str::from_utf8(raw) {
            Ok(text) => Ok(text.to_owned()),
            Err(_) if self.reporter.may_recover() => {
                let (text, repairs) = crate::docs::import::xml_repair::decode_text_lossy(raw);
                self.reporter.repair_all(repairs);
                Ok(text)
            }
            Err(_) => Err(ImportError::MalformedXml),
        }
    }

    fn decode_text(&mut self, raw: &[u8]) -> Result<String, ImportError> {
        let text = self.decode_bytes(raw)?;
        match quick_xml::escape::unescape(&text) {
            Ok(decoded) => Ok(decoded.into_owned()),
            Err(_) if self.reporter.may_recover() => {
                self.reporter.repair(
                    crate::docs::import::recovery::Repair::in_role(
                        crate::docs::import::recovery::RepairKind::UndeclaredEntityRemoved,
                        self.role,
                    )
                    .with_detail("an unresolvable reference in run text"),
                );
                Ok(text)
            }
            Err(_) => Err(ImportError::MalformedXml),
        }
    }

    fn run(&mut self, xml: &[u8]) -> Result<(), ImportError> {
        let mut reader = Reader::from_reader(xml);
        let mut buffer = Vec::new();
        loop {
            let event = match reader.read_event_into(&mut buffer) {
                Ok(event) => event,
                Err(_) if self.reporter.may_recover() => {
                    let recovered = self.blocks.len();
                    self.reporter.repair(
                        crate::docs::import::recovery::Repair::in_role(
                            crate::docs::import::recovery::RepairKind::BodyStoppedAtDamage,
                            self.role,
                        )
                        .with_detail(&format!("{recovered} blocks read before the damage")),
                    );
                    break;
                }
                Err(_) => return Err(ImportError::MalformedXml),
            };
            self.capture_pict_event(&event);
            if self.math_depth > 0 {
                self.capture_math_event(event)?;
                buffer.clear();
                continue;
            }
            match event {
                Event::Eof => break,
                Event::DocType(_) if self.reporter.may_recover() => {
                    self.reporter
                        .repair(crate::docs::import::recovery::Repair::in_role(
                            crate::docs::import::recovery::RepairKind::DoctypeRemoved,
                            self.role,
                        ));
                }
                Event::DocType(_) => return Err(ImportError::MalformedXml),
                Event::Start(element) => {
                    self.depth += 1;
                    if self.depth > self.config.max_depth {
                        return Err(ImportError::LimitExceeded { limit: "xml_depth" });
                    }
                    self.push_namespace_declarations(&element);
                    if is_math_root(element.local_name().as_ref()) && self.math_allowed() {
                        self.begin_math(&element)?;
                    } else {
                        self.on_start(element.local_name().as_ref(), &element, false)?;
                    }
                }
                Event::Empty(element) => {
                    if is_math_root(element.local_name().as_ref()) && self.math_allowed() {
                        self.emit_empty_math(&element)?;
                    } else {
                        self.on_start(element.local_name().as_ref(), &element, true)?;
                        self.on_end(element.local_name().as_ref())?;
                    }
                }
                Event::End(element) => {
                    self.on_end(element.local_name().as_ref())?;
                    self.pop_namespace_declarations();
                    self.depth = self.depth.saturating_sub(1);
                }
                Event::Text(text) if self.capturing_anchor_axis() => {
                    let raw = text.into_inner();
                    let raw =
                        std::str::from_utf8(raw.as_ref()).map_err(|_| ImportError::MalformedXml)?;
                    if let Some(anchor) = self.pending_anchor.as_mut()
                        && anchor.capture_buffer.len() + raw.len() <= 64
                    {
                        anchor.capture_buffer.push_str(raw);
                    }
                }
                Event::GeneralRef(reference) if self.capturing_anchor_axis() => {
                    let decoded = crate::docs::import::decode_xml_reference(&reference)?;
                    if let Some(anchor) = self.pending_anchor.as_mut()
                        && anchor.capture_buffer.len() + decoded.len() <= 64
                    {
                        anchor.capture_buffer.push_str(&decoded);
                    }
                }
                Event::Text(text) if self.relative_size_pct.is_some() => {
                    let raw = text.into_inner();
                    let raw =
                        std::str::from_utf8(raw.as_ref()).map_err(|_| ImportError::MalformedXml)?;
                    if let Some(buffer) = self.relative_size_pct.as_mut()
                        && buffer.len() + raw.len() <= 32
                    {
                        buffer.push_str(raw);
                    }
                }
                Event::Text(text) if self.in_text || self.in_instr => {
                    let raw = text.into_inner();
                    let decoded = self.decode_text(raw.as_ref())?;
                    self.push_text(&decoded)?;
                }
                Event::GeneralRef(reference) if self.in_text || self.in_instr => {
                    match crate::docs::import::decode_xml_reference(&reference) {
                        Ok(decoded) => self.push_text(&decoded)?,
                        Err(error) if self.reporter.may_recover() => {
                            let name = reference
                                .decode()
                                .map(std::borrow::Cow::into_owned)
                                .unwrap_or_default();
                            self.reporter.repair(
                                crate::docs::import::recovery::Repair::in_role(
                                    crate::docs::import::recovery::RepairKind::UndeclaredEntityRemoved,
                                    self.role,
                                )
                                .with_detail(&name),
                            );
                            let _ = error;
                        }
                        Err(error) => return Err(error),
                    }
                }
                Event::CData(cdata) if self.in_text || self.in_instr => {
                    let raw = cdata.into_inner();
                    let text = self.decode_bytes(raw.as_ref())?;
                    self.push_text(&text)?;
                }
                _ => {}
            }
            buffer.clear();
        }
        for _ in std::mem::take(&mut self.pending_bookmark_ends) {
            self.reporter.report(b"bookmarkEnd");
        }
        Ok(())
    }

    fn capture_pict_event(&mut self, event: &Event<'_>) {
        let pict_start = matches!(event, Event::Start(e) if e.local_name().as_ref() == b"pict");
        let pict_end = matches!(event, Event::End(e) if e.local_name().as_ref() == b"pict");
        if pict_start && self.vml_capture.is_none() {
            self.vml_capture = Some(Writer::new(Vec::new()));
            self.vml_capture_depth = 0;
        }
        if self.vml_capture.is_none() {
            return;
        }
        if let Some(writer) = self.vml_capture.as_mut() {
            let _ = writer.write_event(event.borrow());
        }
        if pict_start {
            self.vml_capture_depth += 1;
        } else if pict_end {
            self.vml_capture_depth = self.vml_capture_depth.saturating_sub(1);
            if self.vml_capture_depth == 0
                && let Some(writer) = self.vml_capture.take()
            {
                self.pending_pict_xml = String::from_utf8(writer.into_inner()).ok();
            }
        }
    }

    fn math_allowed(&self) -> bool {
        self.paragraph_open
            && self.mc_skip_depth == 0
            && self.pr_change_depth == 0
            && self.sdt_prop_depth == 0
            && self.ppr_depth == 0
            && self.rpr_depth == 0
    }

    fn begin_math(&mut self, element: &BytesStart<'_>) -> Result<(), ImportError> {
        let mut writer = Writer::new(Vec::new());
        writer
            .write_event(Event::Start(element.borrow()))
            .map_err(|_| ImportError::MalformedXml)?;
        self.math_writer = Some(writer);
        self.math_text.clear();
        self.math_in_t = false;
        self.math_depth = 1;
        Ok(())
    }

    fn emit_empty_math(&mut self, element: &BytesStart<'_>) -> Result<(), ImportError> {
        let mut writer = Writer::new(Vec::new());
        writer
            .write_event(Event::Empty(element.borrow()))
            .map_err(|_| ImportError::MalformedXml)?;
        let omml = String::from_utf8(writer.into_inner()).map_err(|_| ImportError::MalformedXml)?;
        self.push_segment(Segment::Math {
            expression: crate::docs::import::math::parse_math_expression(&omml),
            omml,
            text: String::new(),
        });
        Ok(())
    }

    fn capture_math_event(&mut self, event: Event<'_>) -> Result<(), ImportError> {
        match &event {
            Event::Start(el) => {
                self.depth += 1;
                if self.depth > self.config.max_depth {
                    return Err(ImportError::LimitExceeded { limit: "xml_depth" });
                }
                self.math_depth += 1;
                self.math_in_t = el.local_name().as_ref() == b"t";
            }
            Event::End(_) => {
                self.pop_namespace_declarations();
                self.depth = self.depth.saturating_sub(1);
                self.math_depth -= 1;
                self.math_in_t = false;
            }
            Event::Eof => return Err(ImportError::MalformedXml),
            Event::Text(text) if self.math_in_t => {
                let raw = text.decode().map_err(|_| ImportError::MalformedXml)?;
                let decoded =
                    quick_xml::escape::unescape(&raw).map_err(|_| ImportError::MalformedXml)?;
                self.push_math_text(&decoded)?;
            }
            Event::GeneralRef(reference) if self.math_in_t => {
                let decoded = crate::docs::import::decode_xml_reference(reference)?;
                self.push_math_text(&decoded)?;
            }
            _ => {}
        }
        let writer = self
            .math_writer
            .as_mut()
            .expect("math writer present while capturing");
        writer
            .write_event(event)
            .map_err(|_| ImportError::MalformedXml)?;
        if writer.get_ref().len() > MAX_MATH_BYTES {
            return Err(ImportError::LimitExceeded {
                limit: "math_bytes",
            });
        }
        if self.math_depth == 0 {
            self.finish_math()?;
        }
        Ok(())
    }

    fn push_math_text(&mut self, text: &str) -> Result<(), ImportError> {
        self.text_bytes = self.text_bytes.saturating_add(text.len());
        if self.text_bytes > self.config.max_text_bytes {
            return Err(ImportError::LimitExceeded {
                limit: "text_bytes",
            });
        }
        self.math_text.push_str(text);
        Ok(())
    }

    fn finish_math(&mut self) -> Result<(), ImportError> {
        let writer = self.math_writer.take().expect("math writer present");
        let omml = String::from_utf8(writer.into_inner()).map_err(|_| ImportError::MalformedXml)?;
        let text = std::mem::take(&mut self.math_text);
        self.math_in_t = false;
        let expression = crate::docs::import::math::parse_math_expression(&omml);
        if expression.is_none() {
            self.reporter.report_retained_in_model(b"oMath", omml.len());
        }
        self.push_segment(Segment::Math {
            omml,
            text,
            expression,
        });
        Ok(())
    }

    fn push_text(&mut self, text: &str) -> Result<(), ImportError> {
        self.text_bytes = self.text_bytes.saturating_add(text.len());
        if self.text_bytes > self.config.max_text_bytes {
            return Err(ImportError::LimitExceeded {
                limit: "text_bytes",
            });
        }
        if self.in_instr {
            self.instr_buffer.push_str(text);
        } else {
            self.text_buffer.push_str(text);
        }
        Ok(())
    }

    fn push_namespace_declarations(&mut self, element: &BytesStart<'_>) {
        for attribute in element.attributes() {
            let Ok(attribute) = attribute else { continue };
            if attribute.key.prefix().map(|prefix| prefix.into_inner()) != Some(b"xmlns".as_slice())
            {
                continue;
            }
            if self.namespaces.len() >= MAX_TRACKED_NAMESPACES {
                return;
            }
            let Ok(raw) = std::str::from_utf8(attribute.value.as_ref()) else {
                continue;
            };
            let Ok(uri) = quick_xml::escape::unescape(raw) else {
                continue;
            };
            self.namespaces.push(NamespaceDeclaration {
                depth: self.depth,
                prefix: attribute.key.local_name().as_ref().to_vec(),
                uri: uri.as_bytes().to_vec(),
            });
        }
    }

    fn prefix_uri(&self, prefix: &[u8]) -> Option<&[u8]> {
        self.namespaces
            .iter()
            .rev()
            .find(|declaration| declaration.prefix == prefix)
            .map(|declaration| declaration.uri.as_slice())
    }

    fn is_vml_vocabulary(&self, element: &BytesStart<'_>) -> bool {
        let name = element.name();
        let Some(prefix) = name.prefix() else {
            return false;
        };
        self.prefix_uri(prefix.as_ref())
            .is_some_and(crate::docs::import::vml_retain::is_vml_namespace)
    }

    fn pop_namespace_declarations(&mut self) {
        while self
            .namespaces
            .last()
            .is_some_and(|declaration| declaration.depth >= self.depth)
        {
            self.namespaces.pop();
        }
    }

    fn choice_is_supported(&self, element: &BytesStart<'_>) -> bool {
        let Some(requires) = attribute_value(element, b"Requires") else {
            return true;
        };
        requires.split_ascii_whitespace().all(|prefix| {
            self.namespaces
                .iter()
                .rev()
                .find(|declaration| declaration.prefix == prefix.as_bytes())
                .is_some_and(|declaration| is_supported_mce_namespace(&declaration.uri))
        })
    }

    fn report_identity_attributes(&mut self, local: &[u8], element: &BytesStart<'_>) {
        if !matches!(local, b"p" | b"r" | b"tr" | b"sectPr") {
            return;
        }
        for attribute in element.attributes().with_checks(false).flatten() {
            let name = attribute.key.local_name();
            let name = name.as_ref();
            if crate::docs::import::report::is_revision_save_id_attribute(name) {
                self.reporter.report_rsid();
            } else if matches!(name, b"paraId" | b"textId")
                && self.note_container != Some(b"comment")
            {
                self.reporter.report_attribute(local, name);
            }
        }
    }

    fn anchor_wrap_side(&mut self, local: &[u8], element: &BytesStart<'_>) -> Option<WrapSide> {
        let raw = attribute_value(element, b"wrapText")?;
        match wrap_side(&raw) {
            Some(side) => Some(side),
            None => {
                self.reporter.report_attribute(local, b"wrapText");
                None
            }
        }
    }

    fn on_start(
        &mut self,
        local: &[u8],
        element: &BytesStart<'_>,
        self_closing: bool,
    ) -> Result<(), ImportError> {
        if self.mc_skip_depth > 0 {
            self.mc_skip_depth += 1;
            return Ok(());
        }
        self.elements += 1;
        if self.elements > self.config.max_elements {
            return Err(ImportError::LimitExceeded {
                limit: "xml_elements",
            });
        }
        self.report_identity_attributes(local, element);
        match local {
            _ if self.cust_geom.is_some() => {
                self.custom_geometry_start(local, element);
            }
            b"rPrChange" if self.in_document && (self.rpr_depth > 0 || self.mark_rpr_depth > 0) => {
                self.begin_run_prop_change(element);
            }
            b"pPrChange" if self.in_document && self.ppr_depth > 0 => {
                let saved = std::mem::take(&mut self.paragraph_properties);
                self.prop_change.push(PropChangeCapture::Paragraph {
                    meta: PropChangeMeta::from_element(element),
                    saved,
                });
            }
            b"tblPrChange" if self.in_document && self.tblpr_depth > 0 => {
                if let Some(saved) = self.tables.take_table_properties() {
                    self.prop_change.push(PropChangeCapture::Table {
                        meta: PropChangeMeta::from_element(element),
                        saved,
                    });
                }
            }
            b"trPrChange" if self.in_document && self.trpr_depth > 0 => {
                if let Some(saved) = self.tables.take_row_properties() {
                    self.prop_change.push(PropChangeCapture::Row {
                        meta: PropChangeMeta::from_element(element),
                        saved,
                    });
                }
            }
            b"tcPrChange" if self.in_document && self.tcpr_depth > 0 => {
                if let Some(saved) = self.tables.take_cell_properties() {
                    self.prop_change.push(PropChangeCapture::Cell {
                        meta: PropChangeMeta::from_element(element),
                        saved,
                    });
                }
            }
            b"tblGridChange"
                if self.in_document
                    && self.tables.is_active()
                    && self.suppressed_tbl_depth == 0 =>
            {
                if let Some(saved) = self.tables.take_grid() {
                    self.prop_change.push(PropChangeCapture::Grid {
                        meta: PropChangeMeta::from_element(element),
                        saved,
                    });
                }
            }
            b"sectPrChange" if self.section.is_some() => {
                self.section_change_meta = Some(PropChangeMeta::from_element(element));
                self.saved_section = self.section.take();
            }
            b"sectPrChange" | b"numberingChange" if self.in_document => {
                self.pr_change_depth += 1;
                self.reporter.report(local);
            }
            _ if self.pr_change_depth > 0 => {}
            _ if self.pict_depth > 0 && self.is_vml_vocabulary(element) => {
                if local == b"imagedata" && self.pending_embed.is_none() {
                    self.pending_embed = attribute_value(element, b"id");
                }
                if self.vml_shapetype_depth > 0 {
                    self.vml_shapetype_depth += 1;
                } else if local == b"shapetype" {
                    self.vml_shapetype_depth = 1;
                    self.pending_vml_names.push(local.to_vec());
                } else {
                    self.pending_vml_names.push(local.to_vec());
                }
            }
            b"document" => self.in_document = true,
            b"background" if self.in_document && !self.in_body => {
                self.page_background = attribute_value(element, b"color")
                    .filter(|value| value != "auto")
                    .and_then(|value| parse_rgb(&value));
                let has_theme = attribute_value(element, b"themeColor").is_some();
                if self.page_background.is_none() || has_theme {
                    self.reporter.report(b"background");
                }
            }
            b"body"
                if self.in_document && self.note_container.is_none() && self.hf_root.is_none() =>
            {
                self.in_body = true;
            }
            b"comments" if self.note_container == Some(b"comment") => self.in_document = true,
            b"footnotes" if self.note_container == Some(b"footnote") => self.in_document = true,
            b"endnotes" if self.note_container == Some(b"endnote") => self.in_document = true,
            _ if self.note_container == Some(local) && self.in_document => {
                self.open_note(element)?;
            }
            _ if self.skip_note => {
                if matches!(
                    local,
                    b"t" | b"delText"
                        | b"sym"
                        | b"drawing"
                        | b"pict"
                        | b"object"
                        | b"tbl"
                        | b"altChunk"
                        | b"fldChar"
                        | b"fldSimple"
                        | b"instrText"
                ) {
                    self.skip_note_customised = true;
                }
            }
            _ if self.hf_root == Some(local) => {
                self.in_document = true;
                self.in_body = true;
            }
            b"AlternateContent" => self.alt_stack.push(AltFrame {
                selected: false,
                saw_branch: false,
            }),
            b"Choice" | b"Fallback" if !self.alt_stack.is_empty() => {
                let frame = self.alt_stack.last().expect("alt frame");
                let readable =
                    !frame.selected && (local == b"Fallback" || self.choice_is_supported(element));
                let frame = self.alt_stack.last_mut().expect("alt frame");
                frame.saw_branch = true;
                if readable {
                    frame.selected = true;
                } else {
                    self.mc_skip_depth = 1;
                    if local != b"Fallback" {
                        self.reporter.report(local);
                    }
                }
            }
            b"txbxContent" => self.enter_textbox()?,
            b"p" if self.in_body
                && !self.run_open
                && self.ppr_depth == 0
                && self.rpr_depth == 0 =>
            {
                self.paragraph_open = true;
                self.paragraph_id = Some(self.next_id()?);
                self.paragraph_properties = ParagraphProperties::default();
                self.mark_rpr_seen = false;
                self.mark_run_properties = RunProperties::default();
                self.numpr_depth = 0;
                self.pending_num_id = None;
                self.pending_ilvl = 0;
                self.segments.clear();
                for bookmark in std::mem::take(&mut self.pending_bookmark_ends) {
                    self.push_segment(Segment::BookmarkEnd { bookmark });
                }
            }
            b"pPr" if self.paragraph_open && !self.run_open => self.ppr_depth += 1,
            b"pStyle" if self.ppr_depth > 0 => {
                match self.resolve_style(element, StyleKind::Paragraph) {
                    Some(style) => self.paragraph_properties.style_ref = Some(style),
                    None => self.reporter.report(local),
                }
            }
            b"numPr" if self.ppr_depth > 0 => self.numpr_depth += 1,
            b"numId" if self.numpr_depth > 0 => {
                self.pending_num_id = attribute_value(element, b"val");
            }
            b"ilvl" if self.numpr_depth > 0 => {
                self.pending_ilvl = attribute_value(element, b"val")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0);
            }
            b"r" if self.paragraph_open => {
                self.run_open = true;
                self.run_properties = RunProperties::default();
            }
            b"rPr" if self.ppr_depth > 0 && !self.run_open => {
                self.mark_rpr_depth += 1;
                self.mark_rpr_seen = true;
            }
            b"rPr" if self.run_open => self.rpr_depth += 1,
            b"textFill" if self.rpr_depth > 0 => self.text_fill_open = !self_closing,
            b"noFill" if self.text_fill_open && self.rpr_depth > 0 => {
                self.run_properties.no_text_fill = Some(true);
            }
            b"rStyle" if self.rpr_depth > 0 => {
                match self.resolve_style(element, StyleKind::Character) {
                    Some(style) => self.run_properties.style_ref = Some(style),
                    None => self.reporter.report(local),
                }
            }
            b"rStyle" if self.mark_rpr_depth > 0 && self.sdt_prop_depth == 0 => {
                match self.resolve_style(element, StyleKind::Character) {
                    Some(style) => self.mark_run_properties.style_ref = Some(style),
                    None => self.reporter.report(local),
                }
            }
            b"t" if self.run_open => {
                self.in_text = true;
                self.text_buffer.clear();
            }
            b"delText" if self.run_open => {
                self.in_text = true;
                self.text_buffer.clear();
            }
            b"rt" => self.ruby_annotation_depth += 1,
            b"instrText" if self.run_open => {
                self.in_instr = true;
                self.instr_buffer.clear();
            }
            b"footnoteReference" if self.run_open => {
                match attribute_value(element, b"id")
                    .and_then(|id| self.footnote_ids.get(&id).copied())
                {
                    Some(note) => self.push_segment(Segment::NoteReference {
                        kind: NoteKind::Footnote,
                        note,
                    }),
                    None => self.reporter.report(b"footnoteReference"),
                }
            }
            b"endnoteReference" if self.run_open => {
                match attribute_value(element, b"id")
                    .and_then(|id| self.endnote_ids.get(&id).copied())
                {
                    Some(note) => self.push_segment(Segment::NoteReference {
                        kind: NoteKind::Endnote,
                        note,
                    }),
                    None => self.reporter.report(b"endnoteReference"),
                }
            }
            b"footnoteRef" if self.run_open => self.push_segment(Segment::NoteNumberMark {
                kind: NoteKind::Footnote,
                properties: self.run_properties.clone(),
            }),
            b"endnoteRef" if self.run_open => self.push_segment(Segment::NoteNumberMark {
                kind: NoteKind::Endnote,
                properties: self.run_properties.clone(),
            }),
            b"commentReference" if self.run_open => {
                match attribute_value(element, b"id")
                    .and_then(|id| self.comment_ids.get(&id).copied())
                {
                    Some(comment) => self.push_segment(Segment::CommentReference { comment }),
                    None => self.reporter.report(b"commentReference"),
                }
            }
            b"commentRangeStart" if self.paragraph_open && !self.run_open => {
                match attribute_value(element, b"id")
                    .and_then(|id| self.comment_ids.get(&id).copied())
                {
                    Some(comment) => self.push_segment(Segment::CommentRangeStart { comment }),
                    None => self.reporter.report(b"commentRangeStart"),
                }
            }
            b"commentRangeEnd" if self.paragraph_open && !self.run_open => {
                match attribute_value(element, b"id")
                    .and_then(|id| self.comment_ids.get(&id).copied())
                {
                    Some(comment) => self.push_segment(Segment::CommentRangeEnd { comment }),
                    None => self.reporter.report(b"commentRangeEnd"),
                }
            }
            b"bookmarkStart" if self.paragraph_open && !self.run_open => {
                match attribute_value(element, b"name")
                    .filter(|name| !name.is_empty() && name.len() <= 255)
                {
                    Some(name) => {
                        let source = attribute_value(element, b"id").unwrap_or_default();
                        if self.bookmark_ids.contains_key(&source) {
                            self.reporter.report(b"bookmarkStart");
                        } else {
                            let bookmark = BookmarkId::new(self.next_id()?);
                            self.parsed_defs
                                .bookmarks
                                .insert(bookmark, Bookmark { name });
                            self.bookmark_ids.insert(source, bookmark);
                            self.push_segment(Segment::BookmarkStart { bookmark });
                            if attribute_value(element, b"colFirst").is_some()
                                || attribute_value(element, b"colLast").is_some()
                            {
                                self.reporter.report(b"bookmarkStart");
                            }
                        }
                    }
                    None => self.reporter.report(b"bookmarkStart"),
                }
            }
            b"bookmarkEnd" if self.paragraph_open && !self.run_open => {
                match attribute_value(element, b"id")
                    .and_then(|source| self.bookmark_ids.remove(&source))
                {
                    Some(bookmark) => self.push_segment(Segment::BookmarkEnd { bookmark }),
                    None => self.reporter.report(b"bookmarkEnd"),
                }
            }
            b"bookmarkEnd" if !self.paragraph_open && self.in_body => {
                match attribute_value(element, b"id")
                    .and_then(|source| self.bookmark_ids.remove(&source))
                {
                    Some(bookmark) => self.pending_bookmark_ends.push(bookmark),
                    None => self.reporter.report(b"bookmarkEnd"),
                }
            }
            b"moveFromRangeStart" | b"moveToRangeStart"
                if self.paragraph_open && !self.run_open =>
            {
                let kind = if local == b"moveFromRangeStart" {
                    MoveKind::From
                } else {
                    MoveKind::To
                };
                match (
                    attribute_value(element, b"id").filter(|id| !id.is_empty() && id.len() <= 64),
                    attribute_value(element, b"name")
                        .filter(|name| !name.is_empty() && name.len() <= 255),
                ) {
                    (Some(move_id), Some(name)) => {
                        self.push_segment(Segment::MoveRangeStart {
                            kind,
                            move_id,
                            name,
                            author: attribute_value(element, b"author")
                                .filter(|value| !value.is_empty() && value.len() <= 255),
                            date: attribute_value(element, b"date")
                                .filter(|value| !value.is_empty() && value.len() <= 64),
                        });
                    }
                    _ => self.reporter.report(local),
                }
            }
            b"moveFromRangeEnd" | b"moveToRangeEnd" if self.paragraph_open && !self.run_open => {
                let kind = if local == b"moveFromRangeEnd" {
                    MoveKind::From
                } else {
                    MoveKind::To
                };
                match attribute_value(element, b"id").filter(|id| !id.is_empty() && id.len() <= 64)
                {
                    Some(move_id) => self.push_segment(Segment::MoveRangeEnd { kind, move_id }),
                    None => self.reporter.report(local),
                }
            }
            b"fldChar" if self.run_open => {
                let update = field_update_state(element);
                match attribute_value(element, b"fldCharType").as_deref() {
                    Some("begin") => {
                        self.begin_field();
                        self.merge_field_update(update);
                    }
                    Some("separate") => {
                        self.separate_field();
                        self.merge_field_update(update);
                    }
                    Some("end") => {
                        self.merge_field_update(update);
                        self.close_field();
                    }
                    _ => {}
                }
            }
            b"fldSimple" if self.paragraph_open && !self.run_open => {
                self.open_simple_field(element);
            }
            b"ffData" if self.field.is_some() && !self.in_ffdata => {
                self.in_ffdata = true;
                if let Some(field) = self.field.as_mut() {
                    field.form = Some(FormFieldBuilder::default());
                }
            }
            _ if self.in_ffdata => self.ffdata_child(local, element),
            b"tab" if self.run_open => self.push_segment(Segment::Tab),
            b"br" if self.run_open => {
                let kind = break_kind(element);
                self.push_segment(Segment::Break(kind));
            }
            b"sym" if self.run_open => match symbol_glyph(element) {
                Some((font, char)) => self.push_segment(Segment::Symbol {
                    font,
                    char,
                    properties: self.run_properties.clone(),
                }),
                None => self.reporter.report(b"sym"),
            },
            b"noBreakHyphen" if self.run_open => self.push_segment(Segment::NoBreakHyphen),
            b"softHyphen" if self.run_open => self.push_segment(Segment::SoftHyphen),
            b"ptab" if self.run_open => {
                let alignment = match attribute_value(element, b"alignment").as_deref() {
                    Some("center") => PositionalTabAlignment::Center,
                    Some("right") => PositionalTabAlignment::Right,
                    _ => PositionalTabAlignment::Left,
                };
                let relative_to = match attribute_value(element, b"relativeTo").as_deref() {
                    Some("indent") => PositionalTabRelativeTo::Indent,
                    _ => PositionalTabRelativeTo::Margin,
                };
                let leader = match attribute_value(element, b"leader").as_deref() {
                    Some("dot") => PositionalTabLeader::Dot,
                    Some("hyphen") => PositionalTabLeader::Hyphen,
                    Some("underscore") => PositionalTabLeader::Underscore,
                    Some("middleDot") => PositionalTabLeader::MiddleDot,
                    _ => PositionalTabLeader::None,
                };
                self.push_segment(Segment::PositionalTab {
                    alignment,
                    relative_to,
                    leader,
                });
            }
            b"hyperlink" if self.paragraph_open && !self.run_open => {
                self.hyperlink_depth += 1;
                let history =
                    attribute_value(element, b"history").is_some_and(|value| is_true(Some(&value)));
                if self.hyperlink_depth == 1 {
                    match self.resolve_hyperlink_target(element) {
                        Some((target, tooltip)) => {
                            self.hyperlink = Some(HyperlinkAccumulator {
                                target,
                                tooltip,
                                history,
                                segments: Vec::new(),
                            });
                            self.wrapper_order.push(WrapperKind::Hyperlink);
                        }
                        None => self.reporter.report(b"hyperlink"),
                    }
                } else {
                    self.reporter.report(b"hyperlink");
                }
            }
            b"ins" | b"del" if self.mark_rpr_depth > 0 && self.ppr_depth > 0 && !self.run_open => {
                let kind = if local == b"ins" {
                    MarkRevisionKind::Insertion
                } else {
                    MarkRevisionKind::Deletion
                };
                self.paragraph_properties.mark_revision = Some(Box::new(MarkRevision {
                    kind,
                    author: attribute_value(element, b"author")
                        .filter(|value| !value.is_empty() && value.len() <= 255),
                    date: attribute_value(element, b"date")
                        .filter(|value| !value.is_empty() && value.len() <= 64),
                    revision_id: attribute_value(element, b"id")
                        .filter(|value| !value.is_empty() && value.len() <= 64),
                }));
                self.suppressed_revision_depth += 1;
            }
            b"ins" | b"del" if self.trpr_depth > 0 => {
                let kind = if local == b"ins" {
                    MarkRevisionKind::Insertion
                } else {
                    MarkRevisionKind::Deletion
                };
                self.tables.set_row_revision(MarkRevision {
                    kind,
                    author: attribute_value(element, b"author")
                        .filter(|value| !value.is_empty() && value.len() <= 255),
                    date: attribute_value(element, b"date")
                        .filter(|value| !value.is_empty() && value.len() <= 64),
                    revision_id: attribute_value(element, b"id")
                        .filter(|value| !value.is_empty() && value.len() <= 64),
                });
                self.suppressed_revision_depth += 1;
            }
            b"ins" | b"del" | b"moveFrom" | b"moveTo" => {
                if self.paragraph_open
                    && !self.run_open
                    && self.ppr_depth == 0
                    && self.rpr_depth == 0
                    && (self.revisions.len() as u32) < MAX_REVISION_DEPTH
                {
                    self.open_revision(local, element);
                } else {
                    self.reporter.report(local);
                    self.suppressed_revision_depth += 1;
                }
            }
            b"drawing" if self.run_open => {
                self.drawing_depth += 1;
                if self.drawing_depth == 1 {
                    self.pending_embed = None;
                    self.pending_extent = None;
                    self.pending_srcrect = None;
                    self.pending_opacity = None;
                    self.pending_inline_descr = None;
                    self.pending_object_name = None;
                    self.pending_inline_hyperlink = None;
                    self.pending_flip_h = false;
                    self.pending_flip_v = false;
                    self.pending_rotation = None;
                    self.drawing_extra = false;
                    self.drawing_emitted_text_box = false;
                    self.blipfill_depth = 0;
                    self.pending_graphic = PendingGraphic::default();
                    self.pending_anchor = None;
                    self.group_stack.clear();
                    self.pending_shape = None;
                    self.pending_group = None;
                    self.xfrm_target = XfrmTarget::None;
                    self.ln_depth = 0;
                    self.style_ref_depth = 0;
                    self.style_ref_dest = None;
                    self.pending_style_ref = None;
                    self.relative_size_pct = None;
                    self.pending_color = None;
                }
            }
            b"graphicData" if self.drawing_depth > 0 && self.pending_graphic.uri.is_none() => {
                self.pending_graphic.uri = attribute_value(element, b"uri");
            }
            b"chart" if self.drawing_depth > 0 && self.pending_graphic.chart_rid.is_none() => {
                self.pending_graphic.chart_rid = attribute_value(element, b"id");
            }
            b"relIds" if self.drawing_depth > 0 => {
                self.pending_graphic.diagram_dm = attribute_value(element, b"dm");
                self.pending_graphic.diagram_lo = attribute_value(element, b"lo");
                self.pending_graphic.diagram_qs = attribute_value(element, b"qs");
                self.pending_graphic.diagram_cs = attribute_value(element, b"cs");
            }
            b"extent" if self.drawing_depth > 0 => {
                if let (Some(cx), Some(cy)) = (attr_i64(element, b"cx"), attr_i64(element, b"cy"))
                    && (0..=MAX_EMU).contains(&cx)
                    && (0..=MAX_EMU).contains(&cy)
                {
                    self.pending_extent = Some(Extent {
                        width_emu: cx,
                        height_emu: cy,
                    });
                }
            }
            b"pctWidth" | b"pctHeight" if self.drawing_depth > 0 => {
                self.relative_size_pct = Some(String::new());
            }
            b"blipFill" if self.drawing_depth > 0 => self.blipfill_depth += 1,
            b"blip" if self.blipfill_depth > 0 && self.pending_embed.is_none() => {
                self.pending_embed = attribute_value(element, b"embed");
            }
            b"srcRect" if self.blipfill_depth > 0 => {
                let edge = |name: &[u8]| {
                    attribute_value(element, name)
                        .and_then(|value| value.trim().parse::<i32>().ok())
                        .unwrap_or(0)
                };
                let crop = CropRect {
                    left: edge(b"l"),
                    top: edge(b"t"),
                    right: edge(b"r"),
                    bottom: edge(b"b"),
                }
                .clamped();
                if !crop.is_identity() {
                    if let Some(shape) =
                        self.pending_shape.as_mut().filter(|shape| shape.is_picture)
                    {
                        shape.srcrect = Some(crop);
                    } else {
                        self.pending_srcrect = Some(crop);
                    }
                }
            }
            b"alphaModFix" if self.blipfill_depth > 0 => {
                let amount = attribute_value(element, b"amt")
                    .and_then(|value| value.trim().parse::<u32>().ok())
                    .unwrap_or(OPACITY_FULL)
                    .min(OPACITY_FULL);
                if amount < OPACITY_FULL {
                    if let Some(shape) =
                        self.pending_shape.as_mut().filter(|shape| shape.is_picture)
                    {
                        shape.opacity = Some(amount);
                    } else {
                        self.pending_opacity = Some(amount);
                    }
                }
            }
            b"anchor" if self.drawing_depth > 0 => {
                let behind_doc = matches!(
                    attribute_value(element, b"behindDoc").as_deref(),
                    Some("1") | Some("true")
                );
                let relative_height = attribute_value(element, b"relativeHeight")
                    .and_then(|value| value.parse::<u32>().ok());
                let mut bounded_distance = |name: &[u8]| {
                    let Some(raw) = attribute_value(element, name) else {
                        return 0;
                    };
                    match raw.parse::<i64>() {
                        Ok(value) if (0..=MAX_EMU).contains(&value) => value,
                        Ok(value) => {
                            self.reporter.report_attribute(b"anchor", name);
                            value.clamp(0, MAX_EMU)
                        }
                        Err(_) => {
                            self.reporter.report_attribute(b"anchor", name);
                            0
                        }
                    }
                };
                let disallow_overlap = matches!(
                    attribute_value(element, b"allowOverlap").as_deref(),
                    Some("0") | Some("false")
                );
                self.pending_anchor = Some(PendingAnchor {
                    behind_doc,
                    disallow_overlap,
                    relative_height,
                    wrap_distances: WrapDistances {
                        top_emu: bounded_distance(b"distT"),
                        bottom_emu: bounded_distance(b"distB"),
                        start_emu: bounded_distance(b"distL"),
                        end_emu: bounded_distance(b"distR"),
                    },
                    ..PendingAnchor::default()
                });
            }
            b"positionH" if self.pending_anchor.is_some() => {
                let relative = attribute_value(element, b"relativeFrom");
                if let Some(anchor) = self.pending_anchor.as_mut() {
                    anchor.h_relative = horizontal_anchor(relative.as_deref());
                    anchor.capture_axis = Some(AnchorAxis::Horizontal);
                }
            }
            b"positionV" if self.pending_anchor.is_some() => {
                let relative = attribute_value(element, b"relativeFrom");
                if let Some(anchor) = self.pending_anchor.as_mut() {
                    anchor.v_relative = vertical_anchor(relative.as_deref());
                    anchor.capture_axis = Some(AnchorAxis::Vertical);
                }
            }
            b"posOffset" if self.capturing_anchor_axis() => {
                if let Some(anchor) = self.pending_anchor.as_mut() {
                    anchor.capture_is_offset = true;
                    anchor.capture_buffer.clear();
                }
            }
            b"align" if self.capturing_anchor_axis() => {
                if let Some(anchor) = self.pending_anchor.as_mut() {
                    anchor.capture_is_offset = false;
                    anchor.capture_buffer.clear();
                }
            }
            b"wrapSquare" | b"wrapTight" | b"wrapThrough" | b"wrapTopAndBottom" | b"wrapNone"
                if self.pending_anchor.is_some() =>
            {
                let side = match local {
                    b"wrapSquare" | b"wrapTight" | b"wrapThrough" => {
                        self.anchor_wrap_side(local, element)
                    }
                    _ => None,
                };
                if let Some(anchor) = self.pending_anchor.as_mut() {
                    anchor.wrap = Some(wrap_mode(local));
                    anchor.wrap_text = side;
                }
            }
            b"wrapPolygon" if self.pending_anchor.is_some() => {
                if let Some(anchor) = self.pending_anchor.as_mut() {
                    anchor.in_wrap_polygon = true;
                    anchor.wrap_polygon = Some(Vec::new());
                }
            }
            b"start" | b"lineTo"
                if self
                    .pending_anchor
                    .as_ref()
                    .is_some_and(|anchor| anchor.in_wrap_polygon) =>
            {
                let point = PointEmu {
                    x_emu: attr_i64(element, b"x").unwrap_or(0),
                    y_emu: attr_i64(element, b"y").unwrap_or(0),
                };
                if let Some(anchor) = self.pending_anchor.as_mut()
                    && let Some(points) = anchor.wrap_polygon.as_mut()
                {
                    points.push(point);
                }
            }
            b"docPr" if self.drawing_depth > 0 => {
                self.nvpr_depth = self.nvpr_depth.saturating_add(1);
                self.drawing_doc_pr(element);
            }
            b"hlinkClick" if self.nvpr_depth > 0 => match self.resolve_hyperlink_target(element) {
                Some((target, tooltip)) => {
                    let link = DrawingHyperlink { target, tooltip };
                    if let Some(shape) = self.pending_shape.as_mut() {
                        shape.hyperlink = Some(link);
                    } else if let Some(anchor) = self.pending_anchor.as_mut() {
                        anchor.hyperlink = Some(link);
                    } else {
                        self.pending_inline_hyperlink = Some(link);
                    }
                }
                None => self.drawing_extra = true,
            },
            b"hlinkClick" | b"svgBlip" if self.drawing_depth > 0 => self.drawing_extra = true,
            b"wgp" | b"grpSp" if self.drawing_depth > 0 => {
                let id = self.next_id()?;
                let anchor = if self.group_stack.is_empty() {
                    self.pending_anchor.as_ref().map(|pending| {
                        (
                            pending.resolve(),
                            self.pending_extent.unwrap_or(ZERO_EXTENT),
                            pending.relative_height,
                        )
                    })
                } else {
                    None
                };
                self.group_stack.push(GroupBuilder {
                    id,
                    anchor,
                    transform: GroupTransform {
                        offset: PointEmu { x_emu: 0, y_emu: 0 },
                        extent: ZERO_EXTENT,
                        child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                        child_extent: ZERO_EXTENT,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    },
                    children: Vec::new(),
                    object_name: ObjectName::default(),
                });
            }
            b"grpSpPr" if !self.group_stack.is_empty() => {
                self.xfrm_target = XfrmTarget::Group;
            }
            b"wsp" | b"cxnSp" if self.drawing_depth > 0 => {
                let id = self.next_id()?;
                self.pending_shape = Some(ShapeBuilder {
                    hyperlink: None,
                    id,
                    is_picture: false,
                    offset: PointEmu { x_emu: 0, y_emu: 0 },
                    extent: ZERO_EXTENT,
                    geometry: ShapeGeometry::Rectangle,
                    preset: None,
                    adjustments: Vec::new(),
                    path: None,
                    in_adjustment_list: false,
                    fill: None,
                    stroke: None,
                    shadow: None,
                    embed: None,
                    descr: None,
                    object_name: ObjectName::default(),
                    srcrect: None,
                    opacity: None,
                    textbox_blocks: None,
                    body_properties: TextBoxBodyProperties::default(),
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                });
            }
            b"pic" if self.drawing_depth > 0 && !self.group_stack.is_empty() => {
                let id = self.next_id()?;
                self.pending_shape = Some(ShapeBuilder {
                    hyperlink: None,
                    id,
                    is_picture: true,
                    offset: PointEmu { x_emu: 0, y_emu: 0 },
                    extent: ZERO_EXTENT,
                    geometry: ShapeGeometry::Rectangle,
                    preset: None,
                    adjustments: Vec::new(),
                    path: None,
                    in_adjustment_list: false,
                    fill: None,
                    stroke: None,
                    shadow: None,
                    embed: None,
                    descr: None,
                    object_name: ObjectName::default(),
                    srcrect: None,
                    opacity: None,
                    textbox_blocks: None,
                    body_properties: TextBoxBodyProperties::default(),
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                });
            }
            b"spPr" if self.drawing_depth > 0 => {
                self.xfrm_target = XfrmTarget::Shape;
            }
            b"bodyPr" if self.pending_shape.is_some() => {
                self.capture_text_box_body_properties(element);
            }
            b"noAutofit" if self.pending_shape.is_some() => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.body_properties.auto_fit = TextBoxAutoFit::None;
                }
            }
            b"spAutoFit" if self.pending_shape.is_some() => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.body_properties.auto_fit = TextBoxAutoFit::Shape;
                }
            }
            b"normAutofit" if self.pending_shape.is_some() => {
                self.capture_normal_text_box_autofit(element);
            }
            b"xfrm" if self.drawing_depth > 0 && self.xfrm_target != XfrmTarget::None => {
                let flip_h = matches!(
                    attribute_value(element, b"flipH").as_deref(),
                    Some("1") | Some("true")
                );
                let flip_v = matches!(
                    attribute_value(element, b"flipV").as_deref(),
                    Some("1") | Some("true")
                );
                let rotation = attr_i32(element, b"rot");
                self.set_xfrm_flip_rot(flip_h, flip_v, rotation);
            }
            b"off" if self.drawing_depth > 0 => {
                if let (Some(x), Some(y)) = (attr_i64(element, b"x"), attr_i64(element, b"y"))
                    && !self.set_xfrm_offset(PointEmu { x_emu: x, y_emu: y })
                {
                    if x != 0 || y != 0 {
                        self.reporter.report(b"off");
                    }
                }
            }
            b"ext" if self.drawing_depth > 0 => {
                if let (Some(cx), Some(cy)) = (attr_i64(element, b"cx"), attr_i64(element, b"cy"))
                    && (0..=MAX_EMU).contains(&cx)
                    && (0..=MAX_EMU).contains(&cy)
                    && !self.set_xfrm_extent(Extent {
                        width_emu: cx,
                        height_emu: cy,
                    })
                {
                    if self
                        .pending_extent
                        .is_some_and(|extent| extent.width_emu != cx || extent.height_emu != cy)
                    {
                        self.reporter.report(b"ext");
                    }
                }
            }
            b"chOff" if self.drawing_depth > 0 && !self.group_stack.is_empty() => {
                if let (Some(x), Some(y)) = (attr_i64(element, b"x"), attr_i64(element, b"y"))
                    && let Some(group) = self.group_stack.last_mut()
                {
                    group.transform.child_offset = PointEmu { x_emu: x, y_emu: y };
                }
            }
            b"chExt" if self.drawing_depth > 0 && !self.group_stack.is_empty() => {
                if let (Some(cx), Some(cy)) = (attr_i64(element, b"cx"), attr_i64(element, b"cy"))
                    && (0..=MAX_EMU).contains(&cx)
                    && (0..=MAX_EMU).contains(&cy)
                    && let Some(group) = self.group_stack.last_mut()
                {
                    group.transform.child_extent = Extent {
                        width_emu: cx,
                        height_emu: cy,
                    };
                }
            }
            b"prstGeom" if self.pending_shape.is_some() => {
                let preset = attribute_value(element, b"prst");
                let typed = preset.as_deref().and_then(typed_preset_geometry);
                let invalid_unknown_preset = typed.is_none()
                    && preset.as_deref().is_some_and(|value| {
                        value.is_empty() || value.len() > MAX_SHAPE_PRESET_BYTES
                    });
                if let Some(shape) = self.pending_shape.as_mut() {
                    let (geometry, retained) = match (typed, preset.as_deref()) {
                        (Some(geometry), _) => (geometry, None),
                        (None, Some(value))
                            if !value.is_empty() && value.len() <= MAX_SHAPE_PRESET_BYTES =>
                        {
                            (ShapeGeometry::Other, Some(value.to_owned()))
                        }
                        _ => (ShapeGeometry::Other, None),
                    };
                    shape.geometry = geometry;
                    shape.preset = retained;
                }
                if invalid_unknown_preset {
                    self.reporter.report(b"prstGeom");
                }
            }
            b"prstGeom" if self.drawing_depth > 0 => {
                if attribute_value(element, b"prst").is_some_and(|preset| preset != "rect") {
                    self.reporter.report(b"prstGeom");
                }
            }
            b"avLst" if self.pending_shape.is_some() => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.in_adjustment_list = true;
                }
            }
            b"gd"
                if self
                    .pending_shape
                    .as_ref()
                    .is_some_and(|shape| shape.in_adjustment_list) =>
            {
                let name = attribute_value(element, b"name");
                let formula = attribute_value(element, b"fmla");
                let valid = name.as_ref().is_some_and(|value| {
                    !value.is_empty() && value.len() <= MAX_SHAPE_GUIDE_NAME_BYTES
                }) && formula.as_ref().is_some_and(|value| {
                    !value.is_empty() && value.len() <= MAX_SHAPE_FORMULA_BYTES
                });
                if let Some(shape) = self.pending_shape.as_mut()
                    && valid
                    && shape.adjustments.len() < MAX_SHAPE_ADJUSTMENTS
                {
                    shape.adjustments.push(ShapeAdjustment {
                        name: name.expect("validated adjustment name"),
                        formula: formula.expect("validated adjustment formula"),
                    });
                } else {
                    self.reporter.report(b"gd");
                }
            }
            b"custGeom" if self.pending_shape.is_some() => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.geometry = ShapeGeometry::Other;
                    shape.preset = None;
                    shape.adjustments.clear();
                    shape.path = None;
                }
                self.cust_geom = Some(CustomGeometryBuilder::default());
            }
            b"effectLst" if self.pending_shape.is_some() && self.ln_depth == 0 => {
                self.effect_depth += 1;
            }
            b"outerShdw"
                if self.effect_depth > 0
                    && self.pending_shape.is_some()
                    && !self.in_outer_shadow =>
            {
                let shadow = self.outer_shadow_of(element);
                self.in_outer_shadow = true;
                self.pending_shadow = Some(shadow);
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.shadow = Some(shadow);
                }
            }
            b"ln" if self.pending_shape.is_some() => {
                if self.ln_depth == 0 {
                    self.ln_dash = None;
                    self.ln_head_end = None;
                    self.ln_tail_end = None;
                }
                self.ln_depth += 1;
                self.ln_width_emu = attr_i64(element, b"w").filter(|w| *w >= 0).unwrap_or(0);
            }
            b"prstDash" if self.ln_depth > 0 => {
                self.ln_dash = attribute_value(element, b"val")
                    .as_deref()
                    .and_then(parse_dash_style);
            }
            b"headEnd" if self.ln_depth > 0 => {
                self.ln_head_end = Some(parse_line_end(element));
            }
            b"tailEnd" if self.ln_depth > 0 => {
                self.ln_tail_end = Some(parse_line_end(element));
            }
            b"ln" if self.drawing_depth > 0 && self.group_stack.is_empty() => {
                self.capturing_picture_border = true;
                self.picture_border_color = None;
                self.ln_depth += 1;
                self.ln_width_emu = attr_i64(element, b"w").filter(|w| *w >= 0).unwrap_or(0);
            }
            b"gradFill" if self.pending_shape.is_some() && self.ln_depth == 0 => {
                self.in_grad_fill = true;
                self.grad_stops.clear();
                self.grad_stop_position = None;
                self.grad_kind = None;
            }
            b"gs" if self.in_grad_fill => {
                self.grad_stop_position =
                    Some(attr_i64(element, b"pos").unwrap_or(0).clamp(0, 100_000) as i32);
            }
            b"lin" if self.in_grad_fill => {
                self.grad_kind = Some(GradientKind::Linear {
                    angle: attr_i64(element, b"ang").unwrap_or(0) as i32,
                });
            }
            b"path" if self.in_grad_fill => {
                self.grad_kind = Some(GradientKind::Radial);
            }
            b"noFill" if self.pending_shape.is_some() => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    if self.ln_depth > 0 {
                        shape.stroke = None;
                    } else {
                        shape.fill = None;
                    }
                }
            }
            b"lnRef" | b"fillRef" | b"effectRef" | b"fontRef" if self.pending_shape.is_some() => {
                self.style_ref_depth += 1;
                self.style_ref_dest = match local {
                    b"fillRef" => Some(ColorDest::StyleRefFill),
                    b"lnRef" => Some(ColorDest::StyleRefLine),
                    _ => None,
                };
                let idx = attribute_value(element, b"idx")
                    .as_deref()
                    .and_then(|value| value.parse::<u32>().ok());
                let reference = self.pending_style_ref.get_or_insert_with(Default::default);
                match local {
                    b"fillRef" => reference.fill_idx = idx,
                    b"lnRef" => reference.line_idx = idx,
                    _ => {}
                }
            }
            b"srgbClr" | b"schemeClr" | b"sysClr"
                if self.pending_shape.is_some()
                    && self.pending_color.is_none()
                    && self.style_ref_depth > 0
                    && self.style_ref_dest.is_some() =>
            {
                let base = match local {
                    b"srgbClr" => attribute_value(element, b"val")
                        .and_then(|hex| parse_rgb(&hex))
                        .map(|rgb| [rgb.r, rgb.g, rgb.b, 255]),
                    b"schemeClr" => attribute_value(element, b"val")
                        .as_deref()
                        .and_then(scheme_slot_index)
                        .map(|index| self.palette[index]),
                    _ => Some([0, 0, 0, 255]),
                };
                if let (Some(base), Some(dest)) = (base, self.style_ref_dest) {
                    self.pending_color = Some(PendingColor {
                        dest,
                        base,
                        lum_mod: None,
                        lum_off: None,
                        tint: None,
                        shade: None,
                        alpha: None,
                        stroke_width_emu: 0,
                    });
                }
            }
            b"srgbClr" | b"schemeClr" | b"sysClr" | b"prstClr"
                if self.effect_depth > 0 && !self.in_outer_shadow => {}
            b"srgbClr" | b"schemeClr" | b"sysClr" | b"prstClr"
                if self.in_outer_shadow
                    && self.pending_shape.is_some()
                    && self.pending_color.is_none() =>
            {
                let base = match local {
                    b"srgbClr" => attribute_value(element, b"val")
                        .and_then(|hex| parse_rgb(&hex))
                        .map(|rgb| [rgb.r, rgb.g, rgb.b, 255]),
                    b"schemeClr" => attribute_value(element, b"val")
                        .as_deref()
                        .and_then(scheme_slot_index)
                        .map(|index| self.palette[index]),
                    b"prstClr" => attribute_value(element, b"val")
                        .as_deref()
                        .and_then(preset_color),
                    _ => Some(
                        attribute_value(element, b"lastClr")
                            .and_then(|hex| parse_rgb(&hex))
                            .map_or([0, 0, 0, 255], |rgb| [rgb.r, rgb.g, rgb.b, 255]),
                    ),
                };
                match base {
                    Some(base) => {
                        self.pending_color = Some(PendingColor {
                            dest: ColorDest::Shadow,
                            base,
                            lum_mod: None,
                            lum_off: None,
                            tint: None,
                            shade: None,
                            alpha: None,
                            stroke_width_emu: 0,
                        });
                    }
                    None => self.reporter.report_attribute(local, b"val"),
                }
            }
            b"srgbClr" | b"schemeClr" | b"sysClr"
                if (self.pending_shape.is_some() || self.capturing_picture_border)
                    && self.pending_color.is_none()
                    && self.style_ref_depth == 0 =>
            {
                let base = match local {
                    b"srgbClr" => attribute_value(element, b"val")
                        .and_then(|hex| parse_rgb(&hex))
                        .map(|rgb| [rgb.r, rgb.g, rgb.b, 255]),
                    b"schemeClr" => attribute_value(element, b"val")
                        .as_deref()
                        .and_then(scheme_slot_index)
                        .map(|index| self.palette[index]),
                    _ => Some([0, 0, 0, 255]),
                };
                if let Some(base) = base {
                    let dest = if self.capturing_picture_border {
                        ColorDest::PictureBorder
                    } else if self.ln_depth > 0 {
                        ColorDest::Stroke
                    } else {
                        ColorDest::Fill
                    };
                    self.pending_color = Some(PendingColor {
                        dest,
                        base,
                        lum_mod: None,
                        lum_off: None,
                        tint: None,
                        shade: None,
                        alpha: None,
                        stroke_width_emu: self.ln_width_emu,
                    });
                }
            }
            b"lumMod" | b"lumOff" | b"tint" | b"shade" | b"alpha"
                if self.pending_color.is_some() =>
            {
                if let Some(color) = self.pending_color.as_mut()
                    && let Some(factor) = attribute_value(element, b"val")
                        .as_deref()
                        .and_then(parse_percent)
                {
                    match local {
                        b"lumMod" => color.lum_mod = Some(factor),
                        b"lumOff" => color.lum_off = Some(factor),
                        b"tint" => color.tint = Some(factor),
                        b"shade" => color.shade = Some(factor),
                        _ => color.alpha = Some(factor),
                    }
                }
            }
            b"cNvPr" if self.pending_shape.is_some() => {
                self.nvpr_depth = self.nvpr_depth.saturating_add(1);
                if let Some(shape) = self.pending_shape.as_mut()
                    && let Some(descr) = attribute_value(element, b"descr")
                    && !descr.is_empty()
                    && descr.len() <= MAX_DESCR_BYTES
                {
                    shape.descr = Some(descr);
                }
                let name = self.read_object_name(element, b"cNvPr");
                if let Some(shape) = self.pending_shape.as_mut() {
                    let locks = shape.object_name.locks;
                    shape.object_name = ObjectName { locks, ..name };
                }
            }
            b"cNvPr" if self.drawing_depth > 0 && self.group_stack.len() > 1 => {
                self.nvpr_depth = self.nvpr_depth.saturating_add(1);
                let name = self.read_object_name(element, b"cNvPr");
                if let Some(group) = self.group_stack.last_mut() {
                    let locks = group.object_name.locks;
                    group.object_name = ObjectName { locks, ..name };
                }
            }
            b"cNvPr" if self.drawing_depth > 0 => {
                self.nvpr_depth = self.nvpr_depth.saturating_add(1);
                if !self.drawing_descr_captured() {
                    self.capture_drawing_descr(element);
                }
                let name = self.read_object_name(element, b"cNvPr");
                let first = self.pending_object_name.take();
                let merged = Self::merge_object_name(first, name);
                self.pending_object_name = Some(merged);
            }
            b"graphicFrameLocks" | b"picLocks" | b"spLocks" | b"grpSpLocks"
                if self.drawing_depth > 0 && self.route_locks(local, element) => {}
            b"pict" if self.run_open => {
                self.pict_depth += 1;
                if self.pict_depth == 1 {
                    self.pending_embed = None;
                }
            }
            b"object" if self.run_open => {
                self.object_depth += 1;
                if self.object_depth == 1 {
                    self.pending_object = PendingObject::default();
                    if let (Some(dxa), Some(dya)) =
                        (attr_i64(element, b"dxaOrig"), attr_i64(element, b"dyaOrig"))
                        && dxa >= 0
                        && dya >= 0
                    {
                        self.pending_object.extent = Some(Extent {
                            width_emu: dxa.saturating_mul(635).min(MAX_EMU),
                            height_emu: dya.saturating_mul(635).min(MAX_EMU),
                        });
                    }
                }
            }
            b"imagedata" if self.object_depth > 0 && self.pending_object.preview_rid.is_none() => {
                self.pending_object.preview_rid = attribute_value(element, b"id");
            }
            b"OLEObject" if self.object_depth > 0 => {
                if self.pending_object.object_rid.is_none() {
                    self.pending_object.object_rid = attribute_value(element, b"id");
                }
                if self.pending_object.prog_id.is_none() {
                    self.pending_object.prog_id = attribute_value(element, b"ProgID");
                }
            }
            b"sectPr"
                if self.in_body
                    && self.frames.is_empty()
                    && self.note_container.is_none()
                    && self.hf_root.is_none()
                    && self.paragraph_open
                    && self.ppr_depth > 0
                    && self.mark_rpr_depth == 0
                    && self.rpr_depth == 0 =>
            {
                self.section = Some(SectionAccumulator::default());
            }
            b"sectPr"
                if self.in_body
                    && self.frames.is_empty()
                    && self.note_container.is_none()
                    && self.hf_root.is_none()
                    && !self.paragraph_open
                    && self.ppr_depth == 0 =>
            {
                self.section = Some(SectionAccumulator::default());
            }
            b"pgSz" if self.section.is_some() => {
                let orientation = match attribute_value(element, b"orient").as_deref() {
                    Some("portrait") => Some(PageOrientation::Portrait),
                    Some("landscape") => Some(PageOrientation::Landscape),
                    None => None,
                    _ => {
                        self.reporter.report(b"pgSz");
                        None
                    }
                };
                if let Some(section) = self.section.as_mut() {
                    section.page_width = twips_attr(element, b"w");
                    section.page_height = twips_attr(element, b"h");
                    section.orientation = orientation;
                }
            }
            b"pgMar" if self.section.is_some() => {
                if let Some(section) = self.section.as_mut() {
                    section.margin_top = twips_attr(element, b"top");
                    section.margin_bottom = twips_attr(element, b"bottom");
                    section.margin_start =
                        twips_attr(element, b"start").or_else(|| twips_attr(element, b"left"));
                    section.margin_end =
                        twips_attr(element, b"end").or_else(|| twips_attr(element, b"right"));
                    section.margin_header = twips_attr(element, b"header");
                    section.margin_footer = twips_attr(element, b"footer");
                    section.margin_gutter = twips_attr(element, b"gutter");
                }
            }
            b"cols" if self.section.is_some() => {
                let space = twips_attr(element, b"space");
                let separator = attribute_value(element, b"sep")
                    .as_deref()
                    .map(|value| is_true(Some(value)));
                let equal_width = attribute_value(element, b"equalWidth")
                    .as_deref()
                    .map(|value| is_true(Some(value)));
                if let Some(section) = self.section.as_mut() {
                    section.columns =
                        attribute_value(element, b"num").and_then(|value| value.parse().ok());
                    section.column_space = space;
                    section.column_separator = separator;
                    section.column_equal_width = equal_width;
                    section.column_defs.clear();
                }
            }
            b"col" if self.section.is_some() => {
                let width = twips_attr(element, b"w");
                let space = twips_attr(element, b"space");
                if let (Some(width), Some(section)) = (width, self.section.as_mut()) {
                    if section.column_defs.len() < 64 {
                        section.column_defs.push(ColumnDef {
                            width_twips: width.clamp(0, 31_680),
                            space_twips: space.map(|v| v.clamp(0, 31_680)),
                        });
                    }
                }
            }
            b"type" if self.section.is_some() => {
                let section_type = match attribute_value(element, b"val").as_deref() {
                    Some("nextPage") => Some(SectionType::NextPage),
                    Some("continuous") => Some(SectionType::Continuous),
                    Some("evenPage") => Some(SectionType::EvenPage),
                    Some("oddPage") => Some(SectionType::OddPage),
                    Some("nextColumn") => Some(SectionType::NextColumn),
                    _ => None,
                };
                match (section_type, self.section.as_mut()) {
                    (Some(value), Some(section)) => section.section_type = Some(value),
                    (None, _) => self.reporter.report(b"type"),
                    _ => {}
                }
            }
            b"titlePg" if self.section.is_some() => {
                let on = is_true(attribute_value(element, b"val").as_deref());
                if let Some(section) = self.section.as_mut() {
                    section.title_page = Some(on);
                }
            }
            b"formProt" if self.section.is_some() => {
                let on = is_true(attribute_value(element, b"val").as_deref());
                if let Some(section) = self.section.as_mut() {
                    section.form_protection = Some(on);
                }
            }
            b"vAlign" if self.section.is_some() => {
                let alignment = match attribute_value(element, b"val").as_deref() {
                    Some("top") => Some(PageVerticalAlignment::Top),
                    Some("center") => Some(PageVerticalAlignment::Center),
                    Some("both") => Some(PageVerticalAlignment::Both),
                    Some("bottom") => Some(PageVerticalAlignment::Bottom),
                    _ => None,
                };
                match (alignment, self.section.as_mut()) {
                    (Some(value), Some(section)) => section.vertical_alignment = Some(value),
                    (None, _) => self.reporter.report(b"vAlign"),
                    _ => {}
                }
            }
            b"pgNumType" if self.section.is_some() => {
                let format = attribute_value(element, b"fmt")
                    .and_then(crate::docs::import::numbering::number_format_from_str);
                let start = attr_i32(element, b"start");
                if let Some(section) = self.section.as_mut() {
                    section.page_number_format = format;
                    section.page_number_start = start;
                }
            }
            b"docGrid" if self.section.is_some() => {
                let grid_type = match attribute_value(element, b"type").as_deref() {
                    Some("default") => Some(DocGridType::Default),
                    Some("lines") => Some(DocGridType::Lines),
                    Some("linesAndChars") => Some(DocGridType::LinesAndChars),
                    Some("snapToChars") => Some(DocGridType::SnapToChars),
                    _ => None,
                };
                let line_pitch = attr_i32(element, b"linePitch");
                let char_space = attr_i32(element, b"charSpace");
                if let Some(section) = self.section.as_mut() {
                    section.doc_grid_type = grid_type;
                    section.doc_grid_line_pitch = line_pitch;
                    section.doc_grid_char_space = char_space;
                }
            }
            b"paperSrc" if self.section.is_some() => {
                let first = attr_i32(element, b"first");
                let other = attr_i32(element, b"other");
                if let Some(section) = self.section.as_mut() {
                    section.paper_first = first;
                    section.paper_other = other;
                }
            }
            b"pgBorders" if self.section.is_some() => {
                let display = match attribute_value(element, b"display").as_deref() {
                    Some("allPages") => Some(PageBorderDisplay::AllPages),
                    Some("firstPage") => Some(PageBorderDisplay::FirstPage),
                    Some("notFirstPage") => Some(PageBorderDisplay::NotFirstPage),
                    _ => None,
                };
                let offset_from = match attribute_value(element, b"offsetFrom").as_deref() {
                    Some("page") => Some(PageBorderOffset::Page),
                    Some("text") => Some(PageBorderOffset::Text),
                    _ => None,
                };
                self.edge_scope = EdgeScope::PageBorders;
                if let Some(section) = self.section.as_mut() {
                    section.page_border_display = display;
                    section.page_border_offset = offset_from;
                }
            }
            b"lnNumType" if self.section.is_some() => {
                let count_by = attr_i32(element, b"countBy");
                let start = attr_i32(element, b"start");
                let distance = attr_i32(element, b"distance");
                let restart = match attribute_value(element, b"restart").as_deref() {
                    Some("newPage") => Some(LineNumberRestart::NewPage),
                    Some("newSection") => Some(LineNumberRestart::NewSection),
                    Some("continuous") => Some(LineNumberRestart::Continuous),
                    _ => None,
                };
                if let Some(section) = self.section.as_mut() {
                    section.line_count_by = count_by;
                    section.line_start = start;
                    section.line_distance = distance;
                    section.line_restart = restart;
                }
            }
            b"footnotePr" if self.section.is_some() => {
                self.section_note_scope = Some(SectionNoteScope::Footnote);
            }
            b"endnotePr" if self.section.is_some() => {
                self.section_note_scope = Some(SectionNoteScope::Endnote);
            }
            b"pos" if self.section_note_scope.is_some() => {
                let position = match attribute_value(element, b"val").as_deref() {
                    Some("pageBottom") => Some(NotePosition::PageBottom),
                    Some("beneathText") => Some(NotePosition::BeneathText),
                    Some("sectEnd") => Some(NotePosition::SectionEnd),
                    Some("docEnd") => Some(NotePosition::DocumentEnd),
                    _ => None,
                };
                match (position, self.section_note_props()) {
                    (Some(value), Some(props)) => props.position = Some(value),
                    (None, _) => self.reporter.report(b"pos"),
                    _ => {}
                }
            }
            b"numFmt" if self.section_note_scope.is_some() => {
                match (
                    crate::docs::import::numbering::number_format(element),
                    self.section_note_props(),
                ) {
                    (Some(value), Some(props)) => props.number_format = Some(value),
                    (None, _) => self.reporter.report(b"numFmt"),
                    _ => {}
                }
            }
            b"numStart" if self.section_note_scope.is_some() => {
                let start = attr_i32(element, b"val");
                if let Some(props) = self.section_note_props() {
                    props.number_start = start;
                }
            }
            b"numRestart" if self.section_note_scope.is_some() => {
                let restart = match attribute_value(element, b"val").as_deref() {
                    Some("continuous") => Some(NoteNumberRestart::Continuous),
                    Some("eachSect") => Some(NoteNumberRestart::EachSection),
                    Some("eachPage") => Some(NoteNumberRestart::EachPage),
                    _ => None,
                };
                match (restart, self.section_note_props()) {
                    (Some(value), Some(props)) => props.number_restart = Some(value),
                    (None, _) => self.reporter.report(b"numRestart"),
                    _ => {}
                }
            }
            b"textDirection" if self.section.is_some() => {
                let direction = match attribute_value(element, b"val").as_deref() {
                    Some("lrTb") => Some(TextDirection::LrTb),
                    Some("tbRl") => Some(TextDirection::TbRl),
                    Some("btLr") => Some(TextDirection::BtLr),
                    _ => None,
                };
                match (direction, self.section.as_mut()) {
                    (Some(value), Some(section)) => section.text_direction = Some(value),
                    (None, _) => self.reporter.report(b"textDirection"),
                    _ => {}
                }
            }
            b"bidi" if self.section.is_some() => {
                let on = is_true(attribute_value(element, b"val").as_deref());
                if let Some(section) = self.section.as_mut() {
                    section.bidi = on;
                }
            }
            b"headerReference" if self.section.is_some() => {
                match attribute_value(element, b"id")
                    .and_then(|id| self.header_ids.get(&id).copied())
                {
                    Some(reference) => {
                        let kind = header_footer_kind(attribute_value(element, b"type").as_deref());
                        if let Some(section) = self.section.as_mut() {
                            section.headers.push(HeaderFooterRef { kind, reference });
                        }
                    }
                    None => self.reporter.report(b"headerReference"),
                }
            }
            b"footerReference" if self.section.is_some() => {
                match attribute_value(element, b"id")
                    .and_then(|id| self.footer_ids.get(&id).copied())
                {
                    Some(reference) => {
                        let kind = header_footer_kind(attribute_value(element, b"type").as_deref());
                        if let Some(section) = self.section.as_mut() {
                            section.footers.push(HeaderFooterRef { kind, reference });
                        }
                    }
                    None => self.reporter.report(b"footerReference"),
                }
            }
            b"tbl" if self.suppressed_tbl_depth > 0 => {
                self.suppressed_tbl_depth += 1;
                self.reporter.report(b"tbl");
            }
            b"tbl"
                if self.in_body
                    && !self.run_open
                    && !self.paragraph_open
                    && self.ppr_depth == 0
                    && self.rpr_depth == 0 =>
            {
                if !self.tables.open_table(&mut *self.ids)? {
                    self.suppressed_tbl_depth = 1;
                    self.reporter.report(b"tbl");
                }
            }
            b"tbl" if self.in_body => {
                self.suppressed_tbl_depth = 1;
                self.reporter.report(b"tbl");
            }
            b"altChunk"
                if self.in_body
                    && !self.run_open
                    && !self.paragraph_open
                    && self.pending_alt_chunk.is_none() =>
            {
                match self.resolve_embedded_part_opt(&attribute_value(element, b"id")) {
                    Some(part) => {
                        self.embedded_part_names.insert(part.part_name.clone());
                        self.pending_alt_chunk = Some(PendingAltChunk {
                            part,
                            properties: AltChunkProperties::default(),
                        });
                    }
                    None => self.reporter.report(b"altChunk"),
                }
            }
            b"matchSrc" if self.pending_alt_chunk.is_some() => {
                if let Some(chunk) = self.pending_alt_chunk.as_mut() {
                    chunk.properties.match_source =
                        Some(is_true(attribute_value(element, b"val").as_deref()));
                }
            }
            b"tblPr" if self.tables.is_active() && self.suppressed_tbl_depth == 0 => {
                self.tblpr_depth += 1;
            }
            b"tr"
                if self.tables.is_active()
                    && self.suppressed_tbl_depth == 0
                    && !self.paragraph_open
                    && !self.run_open =>
            {
                self.tblpr_depth = 0;
                self.tables.open_row(&mut *self.ids)?;
            }
            b"trPr" if self.tables.is_active() && self.suppressed_tbl_depth == 0 => {
                self.trpr_depth += 1;
            }
            b"tc"
                if self.tables.is_active()
                    && self.suppressed_tbl_depth == 0
                    && !self.paragraph_open
                    && !self.run_open =>
            {
                self.tcpr_depth = 0;
                self.trpr_depth = 0;
                self.tables.open_cell(&mut *self.ids)?;
            }
            b"tblGrid" if self.tables.is_active() && self.suppressed_tbl_depth == 0 => {}
            b"gridCol" if self.tables.is_active() && self.suppressed_tbl_depth == 0 => {
                let width = twips_attr(element, b"w").map(|width| width.clamp(0, 31_680));
                self.tables.add_grid_column(width);
            }
            b"tcPr" if self.tables.is_active() && self.suppressed_tbl_depth == 0 => {
                self.tcpr_depth += 1
            }
            b"gridSpan" if self.tcpr_depth > 0 => {
                if let Some(span) =
                    attribute_value(element, b"val").and_then(|value| value.parse::<u32>().ok())
                    && (1..=16_384).contains(&span)
                {
                    self.tables.set_grid_span(span);
                }
            }
            b"vMerge" if self.tcpr_depth > 0 => {
                let restart = attribute_value(element, b"val")
                    .map(|value| value == "restart")
                    .unwrap_or(false);
                self.tables.set_vertical_merge(if restart {
                    VerticalMerge::Restart
                } else {
                    VerticalMerge::Continue
                });
            }
            b"tcW" if self.tcpr_depth > 0 => match parse_table_width(element) {
                Some(width) => self.tables.set_cell_width(width),
                None => self.reporter.report(b"tcW"),
            },
            b"tblStyle" if self.tblpr_depth > 0 => {
                match self.resolve_style(element, StyleKind::Table) {
                    Some(style) => self.tables.set_table_style(style),
                    None => self.reporter.report(local),
                }
            }
            b"bidiVisual" if self.tblpr_depth > 0 => self
                .tables
                .set_table_bidi_visual(is_true(attribute_value(element, b"val").as_deref())),
            b"tblStyleRowBandSize" if self.tblpr_depth > 0 => {
                match attribute_value(element, b"val").and_then(|value| value.parse::<u32>().ok()) {
                    Some(size) => self.tables.set_table_row_band_size(size),
                    None => self.reporter.report(b"tblStyleRowBandSize"),
                }
            }
            b"tblStyleColBandSize" if self.tblpr_depth > 0 => {
                match attribute_value(element, b"val").and_then(|value| value.parse::<u32>().ok()) {
                    Some(size) => self.tables.set_table_col_band_size(size),
                    None => self.reporter.report(b"tblStyleColBandSize"),
                }
            }
            b"jc" if self.tblpr_depth > 0 => match table_alignment(element) {
                Some(alignment) => self.tables.set_table_alignment(alignment),
                None => self.reporter.report(b"jc"),
            },
            b"tblW" if self.tblpr_depth > 0 => match parse_table_width(element) {
                Some(width) => self.tables.set_table_width(width),
                None => self.reporter.report(b"tblW"),
            },
            b"tblLayout" if self.tblpr_depth > 0 => {
                match attribute_value(element, b"type").as_deref() {
                    Some("fixed") => self.tables.set_table_layout(TableLayout::Fixed),
                    Some("autofit") => self.tables.set_table_layout(TableLayout::Autofit),
                    _ => self.reporter.report(b"tblLayout"),
                }
            }
            b"tblLook" if self.tblpr_depth > 0 => self.apply_table_look(element),
            b"tblInd" if self.tblpr_depth > 0 => {
                let is_dxa = attribute_value(element, b"type")
                    .map(|kind| kind == "dxa")
                    .unwrap_or(true);
                match twips_attr(element, b"w") {
                    Some(v) if is_dxa => self.tables.set_table_indent(v.clamp(-31_680, 31_680)),
                    _ => self.reporter.report(b"tblInd"),
                }
            }
            b"tblCellSpacing" if self.tblpr_depth > 0 => {
                let is_dxa = attribute_value(element, b"type")
                    .map(|kind| kind == "dxa")
                    .unwrap_or(true);
                match twips_attr(element, b"w") {
                    Some(v) if is_dxa => self.tables.set_table_cell_spacing(v.clamp(0, 31_680)),
                    _ => self.reporter.report(b"tblCellSpacing"),
                }
            }
            b"tblOverlap" if self.tblpr_depth > 0 => {
                match attribute_value(element, b"val").as_deref() {
                    Some("never") => self.tables.set_table_overlap(TableOverlap::Never),
                    Some("overlap") => self.tables.set_table_overlap(TableOverlap::Overlap),
                    _ => self.reporter.report(b"tblOverlap"),
                }
            }
            b"tblpPr" if self.tblpr_depth > 0 => {
                self.tables
                    .set_table_float_position(table_float_position(element));
            }
            b"tblCaption" if self.tblpr_depth > 0 => match attribute_value(element, b"val") {
                Some(v) if !v.is_empty() && v.len() <= 255 => self.tables.set_table_caption(v),
                _ => self.reporter.report(b"tblCaption"),
            },
            b"tblDescription" if self.tblpr_depth > 0 => match attribute_value(element, b"val") {
                Some(v) if !v.is_empty() && v.len() <= 255 => self.tables.set_table_description(v),
                _ => self.reporter.report(b"tblDescription"),
            },
            b"shd" if self.tblpr_depth > 0 && self.ppr_depth == 0 => {
                let shading = self.parse_shd(element);
                self.tables.set_table_shading(shading);
            }
            b"cnfStyle" if self.trpr_depth > 0 => {
                self.tables
                    .set_row_conditional_format(parse_cnf_style(element));
            }
            b"gridBefore" if self.trpr_depth > 0 => {
                match attribute_value(element, b"val").and_then(|value| value.parse::<u32>().ok()) {
                    Some(count) => self.tables.set_row_grid_before(count),
                    None => self.reporter.report(b"gridBefore"),
                }
            }
            b"gridAfter" if self.trpr_depth > 0 => {
                match attribute_value(element, b"val").and_then(|value| value.parse::<u32>().ok()) {
                    Some(count) => self.tables.set_row_grid_after(count),
                    None => self.reporter.report(b"gridAfter"),
                }
            }
            b"wBefore" if self.trpr_depth > 0 => match parse_table_width(element) {
                Some(width) => self.tables.set_row_w_before(width),
                None => self.reporter.report(b"wBefore"),
            },
            b"wAfter" if self.trpr_depth > 0 => match parse_table_width(element) {
                Some(width) => self.tables.set_row_w_after(width),
                None => self.reporter.report(b"wAfter"),
            },
            b"trHeight" if self.trpr_depth > 0 => {
                let value = attribute_value(element, b"val")
                    .and_then(|value| value.parse::<u32>().ok())
                    .map(|value| value.min(31_680));
                let rule = match attribute_value(element, b"hRule").as_deref() {
                    Some("atLeast") => Some(HeightRule::AtLeast),
                    Some("exact") => Some(HeightRule::Exact),
                    Some("auto") => Some(HeightRule::Auto),
                    _ => None,
                };
                self.tables.set_row_height(value, rule);
            }
            b"cantSplit" if self.trpr_depth > 0 => self
                .tables
                .set_row_cant_split(is_true(attribute_value(element, b"val").as_deref())),
            b"tblHeader" if self.trpr_depth > 0 => self
                .tables
                .set_row_header(is_true(attribute_value(element, b"val").as_deref())),
            b"jc" if self.trpr_depth > 0 => match table_alignment(element) {
                Some(alignment) => self.tables.set_row_alignment(alignment),
                None => self.reporter.report(b"jc"),
            },
            b"tblCellSpacing" if self.trpr_depth > 0 => {
                let is_dxa = attribute_value(element, b"type")
                    .map(|kind| kind == "dxa")
                    .unwrap_or(true);
                match twips_attr(element, b"w") {
                    Some(v) if is_dxa => self.tables.set_row_cell_spacing(v.clamp(0, 31_680)),
                    _ => self.reporter.report(b"tblCellSpacing"),
                }
            }
            b"cnfStyle" if self.tcpr_depth > 0 => {
                self.tables
                    .set_cell_conditional_format(parse_cnf_style(element));
            }
            b"shd" if self.tcpr_depth > 0 && self.ppr_depth == 0 => {
                let shading = self.parse_shd(element);
                self.tables.set_cell_shading(shading);
            }
            b"tblBorders" if self.tblpr_depth > 0 => self.edge_scope = EdgeScope::Borders,
            b"tcBorders" if self.tcpr_depth > 0 => self.edge_scope = EdgeScope::Borders,
            b"tblCellMar" if self.tblpr_depth > 0 => self.edge_scope = EdgeScope::Margins,
            b"tcMar" if self.tcpr_depth > 0 => self.edge_scope = EdgeScope::Margins,
            b"pBdr" if self.ppr_depth > 0 && self.rpr_depth == 0 && self.mark_rpr_depth == 0 => {
                self.edge_scope = EdgeScope::ParagraphBorders;
            }
            b"top" | b"start" | b"left" | b"bottom" | b"end" | b"right" | b"insideH"
            | b"insideV" | b"between" | b"bar"
                if self.edge_scope != EdgeScope::None =>
            {
                self.apply_table_edge(local, element);
            }
            b"shd" if self.ppr_depth > 0 && self.rpr_depth == 0 && self.mark_rpr_depth == 0 => {
                self.paragraph_properties.shading = self.parse_shd(element);
            }
            b"bdr" if self.rpr_depth > 0 => match self.build_border_edge(element) {
                Some(edge) => self.run_properties.border = Some(edge),
                None => self.reporter.report(b"bdr"),
            },
            b"shd" if self.rpr_depth > 0 => {
                self.run_properties.shading = self.parse_shd(element);
            }
            b"tabs" if self.ppr_depth > 0 && self.mark_rpr_depth == 0 => self.in_tabs = true,
            b"tab" if self.in_tabs => self.apply_tab_stop(element),
            b"vAlign" if self.tcpr_depth > 0 => match attribute_value(element, b"val").as_deref() {
                Some("top") => self
                    .tables
                    .set_cell_vertical_alignment(CellVerticalAlignment::Top),
                Some("center") => self
                    .tables
                    .set_cell_vertical_alignment(CellVerticalAlignment::Center),
                Some("bottom") => self
                    .tables
                    .set_cell_vertical_alignment(CellVerticalAlignment::Bottom),
                _ => self.reporter.report(b"vAlign"),
            },
            b"noWrap" if self.tcpr_depth > 0 => self
                .tables
                .set_cell_no_wrap(is_true(attribute_value(element, b"val").as_deref())),
            b"textDirection" if self.tcpr_depth > 0 => {
                match attribute_value(element, b"val").as_deref() {
                    Some("lrTb") => self.tables.set_cell_text_direction(TextDirection::LrTb),
                    Some("tbRl") => self.tables.set_cell_text_direction(TextDirection::TbRl),
                    Some("btLr") => self.tables.set_cell_text_direction(TextDirection::BtLr),
                    _ => self.reporter.report(b"textDirection"),
                }
            }
            b"textDirection"
                if self.ppr_depth > 0 && self.rpr_depth == 0 && self.mark_rpr_depth == 0 =>
            {
                match attribute_value(element, b"val").as_deref() {
                    Some("lrTb") => {
                        self.paragraph_properties.text_direction = Some(TextDirection::LrTb)
                    }
                    Some("tbRl") => {
                        self.paragraph_properties.text_direction = Some(TextDirection::TbRl)
                    }
                    Some("btLr") => {
                        self.paragraph_properties.text_direction = Some(TextDirection::BtLr)
                    }
                    _ => self.reporter.report(b"textDirection"),
                }
            }
            b"tcFitText" if self.tcpr_depth > 0 => self
                .tables
                .set_cell_fit_text(is_true(attribute_value(element, b"val").as_deref())),
            b"hideMark" if self.tcpr_depth > 0 => self
                .tables
                .set_cell_hide_mark(is_true(attribute_value(element, b"val").as_deref())),
            b"cellIns" | b"cellDel" if self.tcpr_depth > 0 => {
                let kind = if local == b"cellIns" {
                    MarkRevisionKind::Insertion
                } else {
                    MarkRevisionKind::Deletion
                };
                self.tables.set_cell_revision(MarkRevision {
                    kind,
                    author: attribute_value(element, b"author")
                        .filter(|value| !value.is_empty() && value.len() <= 255),
                    date: attribute_value(element, b"date")
                        .filter(|value| !value.is_empty() && value.len() <= 64),
                    revision_id: attribute_value(element, b"id")
                        .filter(|value| !value.is_empty() && value.len() <= 64),
                });
            }
            b"cellMerge" if self.tcpr_depth > 0 => {
                self.tables.set_cell_merge(CellMergeRevision {
                    author: attribute_value(element, b"author")
                        .filter(|value| !value.is_empty() && value.len() <= 255),
                    date: attribute_value(element, b"date")
                        .filter(|value| !value.is_empty() && value.len() <= 64),
                    revision_id: attribute_value(element, b"id")
                        .filter(|value| !value.is_empty() && value.len() <= 64),
                    vmerge: cell_merge_annotation(attribute_value(element, b"vMerge").as_deref()),
                    vmerge_orig: cell_merge_annotation(
                        attribute_value(element, b"vMergeOrig").as_deref(),
                    ),
                });
            }
            b"sdt" => {
                let scope = self.decide_sdt_scope();
                self.sdt_scopes.push(scope);
                match scope {
                    SdtScope::Inline => {
                        self.sdt_depth += 1;
                        self.sdts.push(SdtAccumulator {
                            properties: SdtProperties::default(),
                            segments: Vec::new(),
                        });
                        self.wrapper_order.push(WrapperKind::Sdt);
                    }
                    SdtScope::Block => {
                        self.sdt_depth += 1;
                        self.pending_block_sdt_props.push(SdtProperties::default());
                    }
                    SdtScope::Passthrough => self.reporter.report(b"sdt"),
                }
            }
            b"sdtPr" | b"sdtEndPr" if !self.sdt_scopes.is_empty() => {
                self.sdt_prop_depth += 1;
                self.in_sdt_end_pr = local == b"sdtEndPr";
            }
            b"rPr" if self.sdt_prop_depth > 0 && !self.in_sdt_end_pr && self.sdt_rpr_depth == 0 => {
                if self_closing {
                    if let Some(properties) = self.current_sdt_properties() {
                        properties.run_properties = Some(RunProperties::default());
                    }
                } else {
                    self.sdt_rpr_depth = 1;
                    self.sdt_run_properties = RunProperties::default();
                }
            }
            b"rStyle" if self.sdt_rpr_depth > 0 => {
                match self.resolve_style(element, StyleKind::Character) {
                    Some(style) => self.sdt_run_properties.style_ref = Some(style),
                    None => self.reporter.report(local),
                }
            }
            _ if self.sdt_rpr_depth > 0 => {
                if local == b"rPr" && !self_closing {
                    self.sdt_rpr_depth += 1;
                }
                if !apply_run_property(&mut self.sdt_run_properties, local, element) {
                    self.reporter.report_element(local, element, self_closing);
                }
            }
            b"color" if self.sdt_prop_depth > 0 && !self.in_sdt_end_pr => {
                match attribute_value(element, b"val")
                    .filter(|value| SdtProperties::is_valid_color(value))
                {
                    Some(value) => {
                        if let Some(properties) = self.current_sdt_properties() {
                            properties.color = Some(value);
                        }
                    }
                    None => self.reporter.report(local),
                }
            }
            b"docPartUnique" if self.sdt_prop_depth > 0 => {
                let on = is_true(attribute_value(element, b"val").as_deref());
                if let Some(properties) = self.current_sdt_properties() {
                    properties.doc_part_unique = on;
                }
            }
            b"sdtContent" => {
                if self.sdt_scopes.last() == Some(&SdtScope::Block) {
                    self.enter_sdt_block()?;
                }
            }
            b"richText" | b"text" | b"picture" | b"group" | b"repeatingSection" | b"citation"
            | b"bibliography"
                if self.sdt_prop_depth > 0 =>
            {
                let kind = sdt_control_kind(local);
                if let Some(properties) = self.current_sdt_properties() {
                    properties.control_kind = kind;
                }
            }
            b"comboBox" | b"dropDownList" if self.sdt_prop_depth > 0 => {
                let kind = sdt_control_kind(local);
                if let Some(properties) = self.current_sdt_properties() {
                    properties.control_kind = kind;
                    properties.data = Some(SdtControlData::List(Vec::new()));
                }
            }
            b"date" if self.sdt_prop_depth > 0 => {
                let full_date = attribute_value(element, b"fullDate")
                    .filter(|v| !v.is_empty() && v.len() <= 64);
                if let Some(properties) = self.current_sdt_properties() {
                    properties.control_kind = Some(SdtControlKind::Date);
                    properties.data = Some(SdtControlData::Date(SdtDate {
                        full_date,
                        ..SdtDate::default()
                    }));
                }
            }
            b"checkbox" if self.sdt_prop_depth > 0 => {
                if let Some(properties) = self.current_sdt_properties() {
                    properties.control_kind = Some(SdtControlKind::Checkbox);
                    properties.data = Some(SdtControlData::Checkbox(SdtCheckbox::default()));
                }
            }
            b"listItem" if self.sdt_prop_depth > 0 => {
                let display = attribute_value(element, b"displayText")
                    .filter(|v| !v.is_empty() && v.len() <= 255);
                let value = attribute_value(element, b"value")
                    .filter(|v| v.len() <= 255)
                    .unwrap_or_default();
                if let Some(SdtControlData::List(items)) = self.current_sdt_data()
                    && items.len() < 1024
                {
                    items.push(SdtListItem { display, value });
                }
            }
            b"dateFormat" if self.sdt_prop_depth > 0 => {
                let value =
                    attribute_value(element, b"val").filter(|v| !v.is_empty() && v.len() <= 255);
                if let Some(SdtControlData::Date(date)) = self.current_sdt_data() {
                    date.date_format = value;
                }
            }
            b"lid" if self.sdt_prop_depth > 0 => {
                let value =
                    attribute_value(element, b"val").filter(|v| !v.is_empty() && v.len() <= 64);
                if let Some(SdtControlData::Date(date)) = self.current_sdt_data() {
                    date.lid = value;
                }
            }
            b"calendar" if self.sdt_prop_depth > 0 => {
                let value =
                    attribute_value(element, b"val").filter(|v| !v.is_empty() && v.len() <= 64);
                if let Some(SdtControlData::Date(date)) = self.current_sdt_data() {
                    date.calendar = value;
                }
            }
            b"storeMappedDataAs" if self.sdt_prop_depth > 0 => {
                let value =
                    attribute_value(element, b"val").filter(|v| !v.is_empty() && v.len() <= 64);
                if let Some(SdtControlData::Date(date)) = self.current_sdt_data() {
                    date.store_mapped_as = value;
                }
            }
            b"checked" if self.sdt_prop_depth > 0 => {
                let on = is_true(attribute_value(element, b"val").as_deref());
                if let Some(SdtControlData::Checkbox(checkbox)) = self.current_sdt_data() {
                    checkbox.checked = on;
                }
            }
            b"checkedState" if self.sdt_prop_depth > 0 => {
                let symbol = sdt_checkbox_symbol(element);
                if let Some(SdtControlData::Checkbox(checkbox)) = self.current_sdt_data() {
                    checkbox.checked_state = symbol;
                }
            }
            b"uncheckedState" if self.sdt_prop_depth > 0 => {
                let symbol = sdt_checkbox_symbol(element);
                if let Some(SdtControlData::Checkbox(checkbox)) = self.current_sdt_data() {
                    checkbox.unchecked_state = symbol;
                }
            }
            b"dataBinding" if self.sdt_prop_depth > 0 => {
                let xpath =
                    attribute_value(element, b"xpath").filter(|v| !v.is_empty() && v.len() <= 1024);
                if let Some(xpath) = xpath {
                    let store_item_id = attribute_value(element, b"storeItemID")
                        .filter(|v| !v.is_empty() && v.len() <= 128);
                    let prefix_mappings = attribute_value(element, b"prefixMappings")
                        .filter(|v| !v.is_empty() && v.len() <= 1024);
                    if let Some(properties) = self.current_sdt_properties() {
                        properties.data_binding = Some(SdtDataBinding {
                            xpath,
                            store_item_id,
                            prefix_mappings,
                        });
                    }
                } else {
                    self.reporter.report(b"dataBinding");
                }
            }
            b"lock" if self.sdt_prop_depth > 0 => {
                match attribute_value(element, b"val").as_deref().map(sdt_lock) {
                    Some(Some(lock)) => {
                        if let Some(properties) = self.current_sdt_properties() {
                            properties.lock = Some(lock);
                        }
                    }
                    _ => self.reporter.report(b"lock"),
                }
            }
            b"placeholder" if self.sdt_prop_depth > 0 => {}
            b"docPart" if self.sdt_prop_depth > 0 => {
                let value = self.sdt_bounded_value(element, b"placeholder", 255);
                if let Some(properties) = self.current_sdt_properties() {
                    properties.placeholder = value;
                }
            }
            b"showingPlcHdr" if self.sdt_prop_depth > 0 => {
                let on = is_true(attribute_value(element, b"val").as_deref());
                if let Some(properties) = self.current_sdt_properties() {
                    properties.showing_placeholder = on;
                }
            }
            b"temporary" if self.sdt_prop_depth > 0 => {
                let on = is_true(attribute_value(element, b"val").as_deref());
                if let Some(properties) = self.current_sdt_properties() {
                    properties.temporary = on;
                }
            }
            b"docPartObj" | b"docPartList" if self.sdt_prop_depth > 0 => {
                if local == b"docPartList" {
                    self.reporter.report(local);
                }
                if let Some(properties) = self.current_sdt_properties() {
                    properties.control_kind = Some(SdtControlKind::BuildingBlockGallery);
                }
            }
            b"docPartGallery" if self.sdt_prop_depth > 0 => {
                let value = self.sdt_bounded_value(element, b"docPartGallery", 255);
                if let Some(properties) = self.current_sdt_properties() {
                    properties.gallery = value;
                }
            }
            b"docPartCategory" if self.sdt_prop_depth > 0 => {
                let value = self.sdt_bounded_value(element, b"docPartCategory", 255);
                if let Some(properties) = self.current_sdt_properties() {
                    properties.category = value;
                }
            }
            b"alias" if self.sdt_prop_depth > 0 => {
                let value = self.sdt_bounded_value(element, b"alias", 255);
                if let Some(properties) = self.current_sdt_properties() {
                    properties.alias = value;
                }
            }
            b"tag" if self.sdt_prop_depth > 0 => {
                let value = self.sdt_bounded_value(element, b"tag", 255);
                if let Some(properties) = self.current_sdt_properties() {
                    properties.tag = value;
                }
            }
            b"id" if self.sdt_prop_depth > 0 => {
                let value = self.sdt_bounded_value(element, b"id", 64);
                if let Some(properties) = self.current_sdt_properties() {
                    properties.control_id = value;
                }
            }
            _ if self.sdt_prop_depth > 0 => {
                self.reporter.report_element(local, element, self_closing);
            }
            _ if self.rpr_depth > 0 => {
                if !apply_run_property(&mut self.run_properties, local, element) {
                    self.reporter.report_element(local, element, self_closing);
                }
            }
            _ if self.mark_rpr_depth > 0 => {
                if !apply_run_property(&mut self.mark_run_properties, local, element) {
                    self.reporter.report_element(local, element, self_closing);
                }
            }
            _ if self.ppr_depth > 0 && self.mark_rpr_depth == 0 => {
                if !apply_paragraph_property(&mut self.paragraph_properties, local, element) {
                    self.reporter.report_element(local, element, self_closing);
                }
            }
            _ if self.drawing_depth > 0 && is_drawing_scaffolding(local) => {}
            _ if self.object_depth > 0 && is_object_scaffolding(local) => {}
            _ if self.in_document => self.reporter.report_element(local, element, self_closing),
            _ => {}
        }
        Ok(())
    }

    fn resolve_style(
        &self,
        element: &BytesStart<'_>,
        expected: StyleKind,
    ) -> Option<crate::docs::model::v1::StyleId> {
        let name = attribute_value(element, b"val")?;
        self.styles.resolve(&name, expected)
    }

    fn on_end(&mut self, local: &[u8]) -> Result<(), ImportError> {
        if self.mc_skip_depth > 0 {
            self.mc_skip_depth -= 1;
            return Ok(());
        }
        if matches!(local, b"cNvPr" | b"docPr") {
            self.nvpr_depth = self.nvpr_depth.saturating_sub(1);
        }
        if self.vml_shapetype_depth > 0 {
            self.vml_shapetype_depth -= 1;
        }
        match local {
            b"custGeom" if self.cust_geom.is_some() => {
                self.finish_custom_geometry();
            }
            _ if self.cust_geom.is_some() => {}
            b"pctWidth" | b"pctHeight" => {
                if let Some(buffer) = self.relative_size_pct.take()
                    && buffer.trim().parse::<i64>().is_ok_and(|pct| pct != 0)
                {
                    self.reporter.report(local);
                }
            }
            b"rPrChange" | b"pPrChange" | b"tblPrChange" | b"trPrChange" | b"tcPrChange"
            | b"tblGridChange"
                if self.prop_change_top_matches(local) =>
            {
                self.finish_prop_change();
            }
            b"sectPrChange" if self.section_change_meta.is_some() => {
                let meta = self
                    .section_change_meta
                    .take()
                    .expect("section_change_meta is Some in this arm");
                if self.section.is_none() {
                    self.section = self.saved_section.take();
                }
                if let (Some(prior), Some(section)) =
                    (self.prior_section.take(), self.section.as_mut())
                {
                    section.section_change = Some(meta.into_change(prior));
                }
            }
            b"sectPrChange" | b"numberingChange" if self.pr_change_depth > 0 => {
                self.pr_change_depth = self.pr_change_depth.saturating_sub(1);
            }
            _ if self.pr_change_depth > 0 => {}
            b"document" => self.in_document = false,
            b"body" => self.in_body = false,
            b"altChunk" => {
                if let Some(chunk) = self.pending_alt_chunk.take() {
                    let id = self.next_id()?;
                    let block = BlockNode::AltChunk(Box::new(AltChunk {
                        id,
                        part: chunk.part,
                        properties: chunk.properties,
                    }));
                    if let Some(returned) = self.tables.push_block(block) {
                        self.blocks.push(returned);
                    }
                }
            }
            b"AlternateContent" => {
                if let Some(frame) = self.alt_stack.pop()
                    && frame.saw_branch
                    && !frame.selected
                {
                    self.reporter.report(b"alternateContent:noReadableBranch");
                }
            }
            b"txbxContent" => self.exit_frame()?,
            b"sdtContent" => {
                if self.sdt_scopes.last().is_none()
                    && self.frames.last().map(|frame| frame.kind) == Some(FrameKind::BlockSdt)
                {
                    self.exit_frame()?;
                }
            }
            b"sdtPr" | b"sdtEndPr" => {
                self.sdt_prop_depth = self.sdt_prop_depth.saturating_sub(1);
                self.in_sdt_end_pr = false;
            }
            b"sdt" => match self.sdt_scopes.pop() {
                Some(SdtScope::Inline) => {
                    self.sdt_depth = self.sdt_depth.saturating_sub(1);
                    self.drain_wrappers_above(WrapperKind::Sdt);
                    self.commit_sdt();
                }
                Some(SdtScope::Block) => {
                    self.sdt_depth = self.sdt_depth.saturating_sub(1);
                    self.pending_block_sdt_props.pop();
                }
                Some(SdtScope::Passthrough) | None => {}
            },
            _ if self.note_container == Some(local) => self.close_note()?,
            b"p" if self.paragraph_open => self.finish_paragraph()?,
            b"pPr" => self.ppr_depth = self.ppr_depth.saturating_sub(1),
            b"numPr" => {
                self.numpr_depth = self.numpr_depth.saturating_sub(1);
                if self.numpr_depth == 0 {
                    if let Some(num_id) = self.pending_num_id.take() {
                        if num_id == "0" {
                            self.paragraph_properties.numbering = None;
                            self.paragraph_properties.numbering_none = true;
                        } else {
                            match self
                                .numbering
                                .resolve(self.styles, &num_id, self.pending_ilvl)
                            {
                                Some(reference) => {
                                    self.paragraph_properties.numbering = Some(reference);
                                }
                                None if self
                                    .numbering
                                    .has_unfollowable_style_link(self.styles, &num_id) =>
                                {
                                    self.reporter.report_invalid(b"numStyleLink");
                                }
                                None => self.reporter.report(b"numPr"),
                            }
                        }
                    }
                    self.pending_ilvl = 0;
                }
            }
            b"r" => {
                self.run_open = false;
                self.rpr_depth = 0;
                self.text_fill_open = false;
            }
            b"textFill" => self.text_fill_open = false,
            b"rPr" if self.sdt_rpr_depth > 0 => {
                self.sdt_rpr_depth -= 1;
                if self.sdt_rpr_depth == 0 {
                    let properties = std::mem::take(&mut self.sdt_run_properties);
                    if let Some(open) = self.current_sdt_properties() {
                        open.run_properties = Some(properties);
                    }
                }
            }
            b"rPr" => {
                if self.run_open {
                    self.rpr_depth = self.rpr_depth.saturating_sub(1);
                } else if self.mark_rpr_depth > 0 {
                    self.mark_rpr_depth -= 1;
                } else {
                    self.rpr_depth = self.rpr_depth.saturating_sub(1);
                }
            }
            b"sectPr" if self.section_change_meta.is_some() && self.prior_section.is_none() => {
                if let Some(prior_acc) = self.section.take() {
                    if prior_acc.form_protection.is_some() {
                        self.reporter.report(b"formProt");
                    }
                    self.prior_section = Some(self.build_section_boundary(prior_acc)?);
                }
                self.section = self.saved_section.take();
            }
            b"sectPr" => {
                if let Some(accumulator) = self.section.take() {
                    let id = self.build_section(accumulator)?;
                    if self.paragraph_open && self.ppr_depth > 0 {
                        self.paragraph_properties.section_break = Some(id);
                    }
                }
            }
            b"t" | b"delText" if self.in_text => {
                self.in_text = false;
                let text = std::mem::take(&mut self.text_buffer);
                if !text.is_empty() && self.ruby_annotation_depth == 0 {
                    let properties = self.run_properties.clone();
                    self.push_segment(Segment::Run { properties, text });
                }
            }
            b"rt" if self.ruby_annotation_depth > 0 => {
                self.ruby_annotation_depth -= 1;
                self.reporter.report(b"rt");
            }
            b"instrText" if self.in_instr => {
                self.in_instr = false;
                let text = std::mem::take(&mut self.instr_buffer);
                match self.field.as_mut() {
                    Some(field) if !field.in_result => field.instruction.push_str(&text),
                    _ if !text.is_empty() => self.reporter.report(b"instrText"),
                    _ => {}
                }
            }
            b"fldSimple" if self.field_depth > 0 => self.close_field(),
            b"ffData" if self.in_ffdata => self.in_ffdata = false,
            b"blipFill" => self.blipfill_depth = self.blipfill_depth.saturating_sub(1),
            b"posOffset" | b"align" if self.capturing_anchor_axis() => self.finish_anchor_value(),
            b"positionH" | b"positionV" if self.pending_anchor.is_some() => {
                if let Some(anchor) = self.pending_anchor.as_mut() {
                    anchor.capture_axis = None;
                }
            }
            b"wrapPolygon" if self.pending_anchor.is_some() => {
                if let Some(anchor) = self.pending_anchor.as_mut() {
                    anchor.in_wrap_polygon = false;
                }
            }
            b"effectLst" if self.effect_depth > 0 => {
                self.effect_depth -= 1;
            }
            b"outerShdw" if self.in_outer_shadow => {
                self.in_outer_shadow = false;
                self.pending_shadow = None;
            }
            b"srgbClr" | b"schemeClr" | b"sysClr" | b"prstClr" if self.pending_color.is_some() => {
                self.commit_color();
            }
            b"ln" if self.ln_depth > 0 => {
                self.ln_depth = self.ln_depth.saturating_sub(1);
                if self.ln_depth == 0 {
                    if let Some(shape) = self.pending_shape.as_mut()
                        && let Some(stroke) = shape.stroke.as_mut()
                    {
                        stroke.dash = self.ln_dash;
                        stroke.head_end = self.ln_head_end;
                        stroke.tail_end = self.ln_tail_end;
                    }
                    self.ln_dash = None;
                    self.ln_head_end = None;
                    self.ln_tail_end = None;
                    if self.capturing_picture_border {
                        self.capturing_picture_border = false;
                        if let Some(color) = self.picture_border_color.take() {
                            self.pending_picture_border = Some(ShapeStroke {
                                color,
                                width_emu: self.ln_width_emu,
                                dash: None,
                                head_end: None,
                                tail_end: None,
                            });
                        }
                    }
                }
            }
            b"gradFill" if self.in_grad_fill => {
                self.in_grad_fill = false;
                self.grad_stop_position = None;
                if !self.grad_stops.is_empty() {
                    let stops = std::mem::take(&mut self.grad_stops);
                    let kind = self
                        .grad_kind
                        .take()
                        .unwrap_or(GradientKind::Linear { angle: 0 });
                    if let Some(shape) = self.pending_shape.as_mut() {
                        shape.fill = Some(Fill::Gradient { stops, kind });
                    }
                } else {
                    self.grad_kind = None;
                }
            }
            b"lnRef" | b"fillRef" | b"effectRef" | b"fontRef" if self.style_ref_depth > 0 => {
                self.style_ref_dest = None;
                self.style_ref_depth = self.style_ref_depth.saturating_sub(1);
            }
            b"avLst" if self.pending_shape.is_some() => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.in_adjustment_list = false;
                }
            }
            b"spPr" | b"grpSpPr" if self.drawing_depth > 0 => {
                self.xfrm_target = XfrmTarget::None;
            }
            b"pic"
                if self
                    .pending_shape
                    .as_ref()
                    .is_some_and(|shape| shape.is_picture) =>
            {
                self.commit_shape()?;
            }
            b"wsp" | b"cxnSp" if self.pending_shape.is_some() => {
                self.commit_shape()?;
            }
            b"wgp" | b"grpSp" if !self.group_stack.is_empty() => {
                self.commit_group();
            }
            b"drawing" if self.drawing_depth > 0 => {
                self.drawing_depth -= 1;
                if self.drawing_depth == 0 {
                    self.commit_drawing();
                }
            }
            b"pict" if self.pict_depth > 0 => {
                self.pict_depth -= 1;
                if self.pict_depth == 0 {
                    self.commit_pict()?;
                }
            }
            b"object" if self.object_depth > 0 => {
                self.object_depth -= 1;
                if self.object_depth == 0 {
                    self.commit_object();
                }
            }
            b"hyperlink" if self.hyperlink_depth > 0 => {
                if self.hyperlink_depth == 1 {
                    self.drain_wrappers_above(WrapperKind::Hyperlink);
                    self.commit_hyperlink();
                }
                self.hyperlink_depth = self.hyperlink_depth.saturating_sub(1);
            }
            b"ins" | b"del" | b"moveFrom" | b"moveTo" if self.suppressed_revision_depth > 0 => {
                self.suppressed_revision_depth -= 1;
            }
            b"ins" | b"del" | b"moveFrom" | b"moveTo" if self.top_wrapper_is_revision() => {
                self.commit_revision()
            }
            b"tcPr" => self.tcpr_depth = self.tcpr_depth.saturating_sub(1),
            b"tblPr" => self.tblpr_depth = self.tblpr_depth.saturating_sub(1),
            b"trPr" => self.trpr_depth = self.trpr_depth.saturating_sub(1),
            b"tblBorders" | b"tcBorders" | b"tblCellMar" | b"tcMar" | b"pBdr" | b"pgBorders" => {
                self.edge_scope = EdgeScope::None;
            }
            b"footnotePr" | b"endnotePr" => self.section_note_scope = None,
            b"tabs" => self.in_tabs = false,
            b"tbl" if self.suppressed_tbl_depth > 0 => {
                self.suppressed_tbl_depth -= 1;
            }
            b"tc" if self.tables.is_active() && self.suppressed_tbl_depth == 0 => {
                self.tcpr_depth = 0;
                self.balance_open_field_range()?;
                self.tables.close_cell(&mut *self.ids)?;
            }
            b"tr" if self.tables.is_active() && self.suppressed_tbl_depth == 0 => {
                if !self.tables.close_row() {
                    self.reporter.report(b"tr");
                }
            }
            b"tbl" if self.tables.is_active() => match self.tables.close_table() {
                Some(table) => {
                    if let Some(returned) =
                        self.tables.push_block(BlockNode::Table(Box::new(table)))
                    {
                        self.blocks.push(returned);
                    }
                }
                None => self.reporter.report(b"tbl"),
            },
            _ => {}
        }
        Ok(())
    }

    fn capturing_anchor_axis(&self) -> bool {
        self.pending_anchor
            .as_ref()
            .is_some_and(|anchor| anchor.capture_axis.is_some())
    }

    fn finish_anchor_value(&mut self) {
        let Some(anchor) = self.pending_anchor.as_mut() else {
            return;
        };
        let Some(axis) = anchor.capture_axis else {
            return;
        };
        let is_offset = anchor.capture_is_offset;
        let buffer = std::mem::take(&mut anchor.capture_buffer);
        let value = buffer.trim();
        match (axis, is_offset) {
            (AnchorAxis::Horizontal, true) => {
                if let Ok(emu) = value.parse::<i64>() {
                    anchor.h_position =
                        Some(HorizontalPosition::Offset(emu.clamp(-MAX_EMU, MAX_EMU)));
                }
            }
            (AnchorAxis::Vertical, true) => {
                if let Ok(emu) = value.parse::<i64>() {
                    anchor.v_position =
                        Some(VerticalPosition::Offset(emu.clamp(-MAX_EMU, MAX_EMU)));
                }
            }
            (AnchorAxis::Horizontal, false) => {
                if let Some(align) = horizontal_align(value) {
                    anchor.h_position = Some(HorizontalPosition::Align(align));
                }
            }
            (AnchorAxis::Vertical, false) => {
                if let Some(align) = vertical_align(value) {
                    anchor.v_position = Some(VerticalPosition::Align(align));
                }
            }
        }
    }

    fn set_xfrm_offset(&mut self, point: PointEmu) -> bool {
        match self.xfrm_target {
            XfrmTarget::Group => {
                if let Some(group) = self.group_stack.last_mut() {
                    group.transform.offset = point;
                    return true;
                }
                false
            }
            XfrmTarget::Shape => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.offset = point;
                    return true;
                }
                false
            }
            XfrmTarget::None => false,
        }
    }

    fn set_xfrm_extent(&mut self, extent: Extent) -> bool {
        match self.xfrm_target {
            XfrmTarget::Group => {
                if let Some(group) = self.group_stack.last_mut() {
                    group.transform.extent = extent;
                    return true;
                }
                false
            }
            XfrmTarget::Shape => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.extent = extent;
                    return true;
                }
                false
            }
            XfrmTarget::None => false,
        }
    }

    fn set_xfrm_flip_rot(&mut self, flip_h: bool, flip_v: bool, rotation: Option<i32>) {
        match self.xfrm_target {
            XfrmTarget::Group => {
                if let Some(group) = self.group_stack.last_mut() {
                    group.transform.flip_h = flip_h;
                    group.transform.flip_v = flip_v;
                    group.transform.rotation = rotation;
                }
            }
            XfrmTarget::Shape => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.flip_h = flip_h;
                    shape.flip_v = flip_v;
                    shape.rotation = rotation;
                } else {
                    self.pending_flip_h = flip_h;
                    self.pending_flip_v = flip_v;
                    self.pending_rotation = rotation;
                }
            }
            XfrmTarget::None => {}
        }
    }

    fn capture_text_box_body_properties(&mut self, element: &BytesStart<'_>) {
        let Some(shape) = self.pending_shape.as_ref() else {
            return;
        };
        let mut properties = shape.body_properties;
        let mut invalid = false;
        for (name, target) in [
            (b"lIns".as_slice(), &mut properties.insets.left_emu),
            (b"tIns".as_slice(), &mut properties.insets.top_emu),
            (b"rIns".as_slice(), &mut properties.insets.right_emu),
            (b"bIns".as_slice(), &mut properties.insets.bottom_emu),
        ] {
            if let Some(value) = attribute_value(element, name) {
                match value.parse::<i32>() {
                    Ok(value) => *target = value,
                    Err(_) => invalid = true,
                }
            }
        }
        if let Some(value) = attribute_value(element, b"anchor") {
            properties.vertical_anchor = match value.as_str() {
                "t" => TextBoxVerticalAnchor::Top,
                "ctr" => TextBoxVerticalAnchor::Center,
                "b" => TextBoxVerticalAnchor::Bottom,
                _ => {
                    invalid = true;
                    TextBoxVerticalAnchor::Top
                }
            };
        }
        if let Some(value) = attribute_value(element, b"horzOverflow") {
            properties.horizontal_overflow = match value.as_str() {
                "overflow" => TextBoxHorizontalOverflow::Overflow,
                "clip" => TextBoxHorizontalOverflow::Clip,
                _ => {
                    invalid = true;
                    TextBoxHorizontalOverflow::Overflow
                }
            };
        }
        if let Some(value) = attribute_value(element, b"vertOverflow") {
            properties.vertical_overflow = match value.as_str() {
                "overflow" => TextBoxVerticalOverflow::Overflow,
                "clip" => TextBoxVerticalOverflow::Clip,
                "ellipsis" => TextBoxVerticalOverflow::Ellipsis,
                _ => {
                    invalid = true;
                    TextBoxVerticalOverflow::Overflow
                }
            };
        }
        if let Some(value) = attribute_value(element, b"rot") {
            match value.parse::<i32>() {
                Ok(rotation) => properties.text_rotation = rotation,
                Err(_) => invalid = true,
            }
        }
        if let Some(value) = attribute_value(element, b"vert") {
            match TextBoxVerticalText::from_token(&value) {
                Some(direction) => properties.vertical_text = direction,
                None => invalid = true,
            }
        }
        if let Some(shape) = self.pending_shape.as_mut() {
            shape.body_properties = properties;
        }
        if invalid {
            self.reporter.report(b"bodyPr");
        }
    }

    fn capture_normal_text_box_autofit(&mut self, element: &BytesStart<'_>) {
        let font_scale = attribute_value(element, b"fontScale")
            .as_deref()
            .map(parse_drawing_percentage)
            .unwrap_or(Some(100_000));
        let line_spacing_reduction = attribute_value(element, b"lnSpcReduction")
            .as_deref()
            .map(parse_drawing_percentage)
            .unwrap_or(Some(0));
        let valid = matches!(font_scale, Some(1_000..=100_000))
            && matches!(line_spacing_reduction, Some(0..=100_000));
        if let Some(shape) = self.pending_shape.as_mut() {
            shape.body_properties.auto_fit = if valid {
                TextBoxAutoFit::Normal {
                    font_scale: font_scale.unwrap_or(100_000),
                    line_spacing_reduction: line_spacing_reduction.unwrap_or(0),
                }
            } else {
                TextBoxAutoFit::Normal {
                    font_scale: 100_000,
                    line_spacing_reduction: 0,
                }
            };
        }
        if !valid {
            self.reporter.report(b"normAutofit");
        }
    }

    fn outer_shadow_of(&mut self, element: &BytesStart<'_>) -> ShapeShadow {
        let mut length = |name: &[u8]| -> i64 {
            match attr_i64(element, name) {
                None => {
                    if attribute_value(element, name).is_some() {
                        self.reporter.report_attribute(b"outerShdw", name);
                    }
                    0
                }
                Some(value) if (0..=MAX_EMU).contains(&value) => value,
                Some(value) => {
                    self.reporter.report_attribute(b"outerShdw", name);
                    value.clamp(0, MAX_EMU)
                }
            }
        };
        let blur_rad_emu = length(b"blurRad");
        let dist_emu = length(b"dist");
        let dir = match attr_i64(element, b"dir") {
            None => 0,
            Some(value) => {
                if !(0..i64::from(SHADOW_FULL_TURN)).contains(&value) {
                    self.reporter.report_attribute(b"outerShdw", b"dir");
                }
                #[allow(clippy::cast_possible_truncation)]
                let turned = value.rem_euclid(i64::from(SHADOW_FULL_TURN)) as i32;
                turned
            }
        };
        let alignment = attribute_value(element, b"algn").and_then(|token| {
            let parsed = ShadowAlignment::from_token(&token);
            if parsed.is_none() {
                self.reporter.report_attribute(b"outerShdw", b"algn");
            }
            parsed
        });
        let rot_with_shape = attribute_value(element, b"rotWithShape")
            .map(|value| matches!(value.as_str(), "1" | "true"));
        let int = |name: &[u8]| attr_i64(element, name).and_then(|value| i32::try_from(value).ok());
        ShapeShadow {
            color: Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            blur_rad_emu,
            dist_emu,
            dir,
            alignment,
            rot_with_shape,
            sx: int(b"sx"),
            sy: int(b"sy"),
            kx: int(b"kx"),
            ky: int(b"ky"),
        }
    }

    fn commit_color(&mut self) {
        let Some(color) = self.pending_color.take() else {
            return;
        };
        let rgba = fold_color(&color);
        match color.dest {
            ColorDest::PictureBorder => self.picture_border_color = Some(rgba),
            ColorDest::StyleRefFill | ColorDest::StyleRefLine => {
                let fill = matches!(color.dest, ColorDest::StyleRefFill);
                let reference = self.pending_style_ref.get_or_insert_with(Default::default);
                if fill {
                    reference.fill_color = Some(rgba);
                } else {
                    reference.line_color = Some(rgba);
                }
            }
            ColorDest::Fill if self.in_grad_fill => {
                if let Some(position) = self.grad_stop_position.take() {
                    self.grad_stops.push(GradientStop {
                        position,
                        color: rgba,
                    });
                }
            }
            ColorDest::Fill => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.fill = Some(Fill::Solid(rgba));
                }
            }
            ColorDest::Shadow => {
                if let (Some(shape), Some(mut shadow)) =
                    (self.pending_shape.as_mut(), self.pending_shadow)
                {
                    shadow.color = rgba;
                    shape.shadow = Some(shadow);
                }
            }
            ColorDest::Stroke => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.stroke = Some(ShapeStroke {
                        color: rgba,
                        width_emu: color.stroke_width_emu,
                        dash: None,
                        head_end: None,
                        tail_end: None,
                    });
                }
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn custom_geometry_start(&mut self, local: &[u8], element: &BytesStart<'_>) {
        let value =
            |name: &[u8]| attribute_value(element, name).map(|token| GeometryValue::parse(&token));
        let Some(builder) = self.cust_geom.as_mut() else {
            return;
        };
        match local {
            b"avLst" => builder.list = GeometryList::Adjust,
            b"gdLst" => builder.list = GeometryList::Guide,
            b"ahLst" => builder.list = GeometryList::Handle,
            b"cxnLst" => builder.list = GeometryList::Connection,
            b"pathLst" => builder.list = GeometryList::Path,
            b"gd" => {
                let name = attribute_value(element, b"name")
                    .filter(|name| !name.is_empty() && name.len() <= MAX_SHAPE_GUIDE_NAME_BYTES);
                let formula = attribute_value(element, b"fmla").filter(|formula| {
                    !formula.is_empty() && formula.len() <= MAX_SHAPE_FORMULA_BYTES
                });
                let (Some(name), Some(formula)) = (name, formula) else {
                    builder.unsupported = true;
                    return;
                };
                let guide = ShapeAdjustment { name, formula };
                match builder.list {
                    GeometryList::Adjust if builder.adjustments.len() < MAX_SHAPE_ADJUSTMENTS => {
                        builder.adjustments.push(guide);
                    }
                    GeometryList::Guide if builder.geometry.guides.len() < MAX_SHAPE_GUIDES => {
                        builder.geometry.guides.push(guide);
                    }
                    _ => builder.unsupported = true,
                }
            }
            b"ahXY" | b"ahPolar" => {
                if builder.list != GeometryList::Handle
                    || builder.awaiting_pos
                    || builder.geometry.handles.len() >= MAX_SHAPE_HANDLES
                {
                    builder.unsupported = true;
                    return;
                }
                let mut bad = false;
                let mut bound = |name: &[u8]| match value(name) {
                    Some(Some(parsed)) => Some(parsed),
                    Some(None) => {
                        bad = true;
                        None
                    }
                    None => None,
                };
                let guide = |name: &[u8]| attribute_value(element, name);
                let position = GeometryPoint::literal(0, 0);
                let handle = if local == b"ahXY" {
                    AdjustHandle::Xy {
                        guide_x: guide(b"gdRefX"),
                        min_x: bound(b"minX"),
                        max_x: bound(b"maxX"),
                        guide_y: guide(b"gdRefY"),
                        min_y: bound(b"minY"),
                        max_y: bound(b"maxY"),
                        position,
                    }
                } else {
                    AdjustHandle::Polar {
                        guide_radius: guide(b"gdRefR"),
                        min_radius: bound(b"minR"),
                        max_radius: bound(b"maxR"),
                        guide_angle: guide(b"gdRefAng"),
                        min_angle: bound(b"minAng"),
                        max_angle: bound(b"maxAng"),
                        position,
                    }
                };
                if bad {
                    builder.unsupported = true;
                    return;
                }
                builder.geometry.handles.push(handle);
                builder.awaiting_pos = true;
            }
            b"cxn" => {
                let Some(Some(angle)) = value(b"ang") else {
                    builder.unsupported = true;
                    return;
                };
                if builder.list != GeometryList::Connection
                    || builder.awaiting_pos
                    || builder.geometry.connections.len() >= MAX_SHAPE_CONNECTIONS
                {
                    builder.unsupported = true;
                    return;
                }
                builder.geometry.connections.push(ConnectionSite {
                    angle,
                    position: GeometryPoint::literal(0, 0),
                });
                builder.awaiting_pos = true;
            }
            b"pos" => {
                let (Some(Some(x)), Some(Some(y))) = (value(b"x"), value(b"y")) else {
                    builder.unsupported = true;
                    return;
                };
                let position = GeometryPoint { x, y };
                let slot = match builder.list {
                    GeometryList::Handle => {
                        builder
                            .geometry
                            .handles
                            .last_mut()
                            .map(|handle| match handle {
                                AdjustHandle::Xy { position, .. }
                                | AdjustHandle::Polar { position, .. } => position,
                            })
                    }
                    GeometryList::Connection => builder
                        .geometry
                        .connections
                        .last_mut()
                        .map(|site| &mut site.position),
                    _ => None,
                };
                match slot {
                    Some(slot) if builder.awaiting_pos => {
                        *slot = position;
                        builder.awaiting_pos = false;
                    }
                    _ => builder.unsupported = true,
                }
            }
            b"rect" => {
                let edges = (value(b"l"), value(b"t"), value(b"r"), value(b"b"));
                let (Some(Some(left)), Some(Some(top)), Some(Some(right)), Some(Some(bottom))) =
                    edges
                else {
                    builder.unsupported = true;
                    return;
                };
                builder.geometry.text_rect = Some(GeometryRect {
                    left,
                    top,
                    right,
                    bottom,
                });
            }
            b"path" => {
                if builder.list != GeometryList::Path
                    || builder.pending.is_some()
                    || builder.geometry.paths.len() >= MAX_SHAPE_PATHS
                {
                    builder.unsupported = true;
                    return;
                }
                let extent = |name: &[u8]| attr_i64(element, name).filter(|v| *v > 0).unwrap_or(0);
                let flag = |name: &[u8]| match attribute_value(element, name).as_deref() {
                    None | Some("1" | "true") => Some(true),
                    Some("0" | "false") => Some(false),
                    Some(_) => None,
                };
                let fill = match attribute_value(element, b"fill") {
                    None => Some(PathFill::Norm),
                    Some(token) => PathFill::from_token(&token),
                };
                let (Some(fill), Some(stroke), Some(extrusion_ok)) =
                    (fill, flag(b"stroke"), flag(b"extrusionOk"))
                else {
                    builder.unsupported = true;
                    return;
                };
                builder.geometry.paths.push(ShapePath {
                    width_emu: extent(b"w"),
                    height_emu: extent(b"h"),
                    fill,
                    stroke,
                    extrusion_ok,
                    commands: Vec::new(),
                });
            }
            b"moveTo" | b"lnTo" | b"cubicBezTo" | b"quadBezTo" => {
                if builder.pending.is_some() {
                    builder.unsupported = true;
                    return;
                }
                builder.pending_points.clear();
                builder.pending = Some(match local {
                    b"moveTo" => PathVertexKind::Move,
                    b"lnTo" => PathVertexKind::Line,
                    b"cubicBezTo" => PathVertexKind::Cubic,
                    _ => PathVertexKind::Quad,
                });
            }
            b"arcTo" => {
                let operands = (value(b"wR"), value(b"hR"), value(b"stAng"), value(b"swAng"));
                let (
                    Some(Some(width_radius)),
                    Some(Some(height_radius)),
                    Some(Some(start_angle)),
                    Some(Some(swing_angle)),
                ) = operands
                else {
                    builder.unsupported = true;
                    return;
                };
                if builder.pending.is_some() {
                    builder.unsupported = true;
                    return;
                }
                builder.push(ShapePathCommand::ArcTo {
                    width_radius,
                    height_radius,
                    start_angle,
                    swing_angle,
                });
            }
            b"close" => {
                if builder.pending.is_some() {
                    builder.unsupported = true;
                    return;
                }
                builder.push(ShapePathCommand::Close);
            }
            b"pt" => {
                let Some(kind) = builder.pending else {
                    builder.unsupported = true;
                    return;
                };
                let (Some(Some(x)), Some(Some(y))) = (value(b"x"), value(b"y")) else {
                    builder.unsupported = true;
                    return;
                };
                builder.pending_points.push(GeometryPoint { x, y });
                if builder.pending_points.len() < kind.arity() {
                    return;
                }
                let mut points = core::mem::take(&mut builder.pending_points).into_iter();
                builder.pending = None;
                let mut next = || points.next().expect("arity checked above");
                let command = match kind {
                    PathVertexKind::Move => ShapePathCommand::MoveTo { point: next() },
                    PathVertexKind::Line => ShapePathCommand::LineTo { point: next() },
                    PathVertexKind::Quad => ShapePathCommand::QuadBezTo {
                        control: next(),
                        point: next(),
                    },
                    PathVertexKind::Cubic => ShapePathCommand::CubicBezTo {
                        control1: next(),
                        control2: next(),
                        point: next(),
                    },
                };
                builder.push(command);
            }
            _ => builder.unsupported = true,
        }
    }

    fn finish_custom_geometry(&mut self) {
        let Some(builder) = self.cust_geom.take() else {
            return;
        };
        let usable = !builder.unsupported
            && builder.pending.is_none()
            && !builder.awaiting_pos
            && builder
                .geometry
                .paths
                .iter()
                .any(|path| path.commands.iter().any(ShapePathCommand::is_segment))
            && builder.geometry.check(&builder.adjustments).is_ok();
        match (usable, self.pending_shape.as_mut()) {
            (true, Some(shape)) => {
                shape.adjustments = builder.adjustments;
                shape.path = Some(builder.geometry);
            }
            _ => self.reporter.report(b"custGeom"),
        }
    }

    fn commit_shape(&mut self) -> Result<(), ImportError> {
        let Some(mut shape) = self.pending_shape.take() else {
            return Ok(());
        };
        if let Some(reference) = self.pending_style_ref.take()
            && reference != ShapeStyleRef::default()
        {
            self.parsed_defs.shape_styles.insert(shape.id, reference);
        }
        self.style_ref_dest = None;
        if shape.is_picture {
            shape.embed = self.pending_embed.take();
        }
        if !self.group_stack.is_empty() {
            if let Some(child) = self.shape_to_group_child(shape)
                && let Some(group) = self.group_stack.last_mut()
            {
                group.children.push(child);
            }
            return Ok(());
        }
        let Some(blocks) = shape.textbox_blocks.take() else {
            let Some(pending) = self.pending_anchor.take() else {
                self.reporter.report(b"wsp");
                return Ok(());
            };
            let extent = self
                .pending_extent
                .take()
                .or((shape.extent != ZERO_EXTENT).then_some(shape.extent))
                .unwrap_or(ZERO_EXTENT);
            if shape.extent == ZERO_EXTENT {
                shape.extent = extent;
            }
            let child = self
                .shape_to_group_child(shape)
                .expect("a non-picture, non-text shape always becomes a group child");
            let group = self.vml_group_of(
                pending.resolve(),
                pending.relative_height,
                extent,
                vec![child],
            )?;
            self.pending_group = Some(group);
            return Ok(());
        };
        if blocks.is_empty() {
            self.reporter.report(b"txbxContent");
            return Ok(());
        }
        let shaped = shape.geometry != ShapeGeometry::Rectangle
            || shape.preset.is_some()
            || !shape.adjustments.is_empty();
        let turned =
            shape.rotation.is_some_and(|rotation| rotation != 0) || shape.flip_h || shape.flip_v;
        if (shaped || turned) && shape.path.is_none() && self.pending_anchor.is_some() {
            let pending = self
                .pending_anchor
                .take()
                .expect("checked to be open just above");
            let extent = self
                .pending_extent
                .take()
                .or((shape.extent != ZERO_EXTENT).then_some(shape.extent))
                .unwrap_or(ZERO_EXTENT);
            if shape.extent == ZERO_EXTENT {
                shape.extent = extent;
            }
            shape.textbox_blocks = Some(blocks);
            let Some(child) = self.shape_to_group_child(shape) else {
                return Ok(());
            };
            let group = self.vml_group_of(
                pending.resolve(),
                pending.relative_height,
                extent,
                vec![child],
            )?;
            self.pending_group = Some(group);
            return Ok(());
        }
        if shaped || shape.path.is_some() {
            self.reporter.report(b"prstGeom");
        }
        if turned {
            self.reporter.report(b"rot");
        }
        let docpr = self.pending_object_name.take();
        let own = core::mem::take(&mut shape.object_name);
        let name = Self::merge_object_name(docpr, own);
        self.record_object_name(shape.id, Some(name), ObjectName::GENERIC_TEXT_BOX);
        if shape.offset != (PointEmu { x_emu: 0, y_emu: 0 }) {
            self.reporter.report(b"off");
        }
        if shape.extent != ZERO_EXTENT
            && self
                .pending_extent
                .is_some_and(|frame| frame != shape.extent)
        {
            self.reporter.report(b"ext");
        }
        match self.pending_anchor.take() {
            Some(pending) => {
                let extent = self
                    .pending_extent
                    .take()
                    .or((shape.extent != ZERO_EXTENT).then_some(shape.extent))
                    .unwrap_or(ZERO_EXTENT);
                self.push_segment(Segment::TextBox(TextBox {
                    hyperlink: None,
                    id: shape.id,
                    anchor: Some(pending.resolve()),
                    relative_height: pending.relative_height,
                    extent: Some(extent),
                    fill: shape.fill,
                    border: shape.stroke,
                    body_properties: shape.body_properties,
                    blocks,
                    shadow: shape.shadow,
                }));
                self.drawing_emitted_text_box = true;
            }
            None => {
                let extent = self
                    .pending_extent
                    .or((shape.extent != ZERO_EXTENT).then_some(shape.extent));
                self.push_segment(Segment::TextBox(TextBox {
                    hyperlink: None,
                    id: shape.id,
                    anchor: None,
                    relative_height: None,
                    extent,
                    fill: shape.fill,
                    border: shape.stroke,
                    body_properties: shape.body_properties,
                    blocks,
                    shadow: shape.shadow,
                }));
                self.drawing_emitted_text_box = true;
            }
        }
        Ok(())
    }

    fn shape_to_group_child(&mut self, mut shape: ShapeBuilder) -> Option<GroupChild> {
        let (id, name) = (shape.id, core::mem::take(&mut shape.object_name));
        let child = self.shape_to_group_child_unnamed(shape)?;
        let generic = match child {
            GroupChild::Picture(_) => ObjectName::GENERIC_PICTURE,
            GroupChild::TextBox(_) => ObjectName::GENERIC_CHILD_TEXT_BOX,
            GroupChild::Shape(_) => ObjectName::GENERIC_SHAPE,
            GroupChild::Group(_) => ObjectName::GENERIC_CHILD_GROUP,
        };
        self.record_object_name(id, Some(name), generic);
        Some(child)
    }

    fn shape_to_group_child_unnamed(&mut self, mut shape: ShapeBuilder) -> Option<GroupChild> {
        if shape.is_picture {
            if shape.shadow.is_some() {
                self.reporter.report(b"outerShdw");
            }
            let embed = shape.embed.as_deref()?;
            let media = *self.media_index.get(embed)?;
            return Some(GroupChild::Picture(GroupPicture {
                id: shape.id,
                media,
                offset: shape.offset,
                extent: shape.extent,
                descr: shape.descr,
                crop: shape.srcrect,
                opacity: shape.opacity,
                hyperlink: shape.hyperlink.take(),
                border: shape.stroke,
                flip_h: shape.flip_h,
                flip_v: shape.flip_v,
                rotation: shape.rotation,
            }));
        }
        if let Some(blocks) = shape.textbox_blocks.take() {
            if blocks.is_empty() {
                self.reporter.report(b"txbxContent");
                return None;
            }
            if shape.path.is_some() {
                self.reporter.report(b"custGeom");
            }
            return Some(GroupChild::TextBox(GroupTextBox {
                hyperlink: shape.hyperlink.take(),
                id: shape.id,
                offset: shape.offset,
                extent: shape.extent,
                geometry: shape.geometry,
                preset: shape.preset,
                adjustments: shape.adjustments,
                blocks,
                fill: shape.fill,
                border: shape.stroke,
                body_properties: shape.body_properties,
                flip_h: shape.flip_h,
                flip_v: shape.flip_v,
                rotation: shape.rotation,
                shadow: shape.shadow,
            }));
        }
        Some(GroupChild::Shape(GroupShape {
            hyperlink: shape.hyperlink.take(),
            id: shape.id,
            offset: shape.offset,
            extent: shape.extent,
            geometry: shape.geometry,
            preset: shape.preset,
            adjustments: shape.adjustments,
            path: shape.path,
            fill: shape.fill,
            stroke: shape.stroke,
            flip_h: shape.flip_h,
            flip_v: shape.flip_v,
            rotation: shape.rotation,
            shadow: shape.shadow,
        }))
    }

    fn commit_group(&mut self) {
        let Some(builder) = self.group_stack.pop() else {
            return;
        };
        if builder.children.is_empty() {
            self.reporter.report(b"wgp");
            return;
        }
        match builder.anchor {
            Some((anchor, extent, relative_height)) => {
                self.pending_group = Some(WordprocessingGroup {
                    hyperlink: None,
                    id: builder.id,
                    anchor: Some(anchor),
                    relative_height,
                    extent,
                    transform: builder.transform,
                    children: builder.children,
                });
            }
            None => {
                let nested = WordprocessingGroup {
                    hyperlink: None,
                    id: builder.id,
                    anchor: None,
                    relative_height: None,
                    extent: builder.transform.extent,
                    transform: builder.transform,
                    children: builder.children,
                };
                if let Some(parent) = self.group_stack.last_mut() {
                    parent.children.push(GroupChild::Group(Box::new(nested)));
                    self.record_object_name(
                        builder.id,
                        Some(builder.object_name),
                        ObjectName::GENERIC_CHILD_GROUP,
                    );
                } else {
                    self.reporter.report(b"grpSp");
                }
            }
        }
    }

    fn commit_drawing(&mut self) {
        if let Some(group) = self.pending_group.take() {
            let name = self.pending_object_name.take();
            self.record_object_name(group.id, name, ObjectName::GENERIC_GROUP);
            self.push_segment(Segment::Group(group));
            return;
        }
        let extent = self.pending_extent.take();
        let extra = self.drawing_extra;
        let graphic = std::mem::take(&mut self.pending_graphic);
        let name = self.pending_object_name.take();
        if graphic.declares(GRAPHIC_DATA_CHART_URI)
            && let Some(rid) = &graphic.chart_rid
            && let Some(part) = self.resolve_embedded_part(rid)
        {
            self.embedded_part_names.insert(part.part_name.clone());
            let (anchor, relative_height) = self.take_embedded_anchor();
            self.push_segment(Segment::EmbeddedObject {
                kind: EmbeddedKind::Chart,
                part,
                extra_parts: Vec::new(),
                preview: None,
                extent: extent.unwrap_or(ZERO_EXTENT),
                prog_id: None,
                name,
                anchor,
                relative_height,
            });
            return;
        }
        if graphic.declares(GRAPHIC_DATA_DIAGRAM_URI)
            && let Some(part) = self.resolve_embedded_part_opt(&graphic.diagram_dm)
        {
            self.embedded_part_names.insert(part.part_name.clone());
            let mut extra_parts = Vec::new();
            for rid in [
                &graphic.diagram_lo,
                &graphic.diagram_qs,
                &graphic.diagram_cs,
            ] {
                if let Some(extra_part) = self.resolve_embedded_part_opt(rid) {
                    self.embedded_part_names
                        .insert(extra_part.part_name.clone());
                    extra_parts.push(extra_part);
                }
            }
            let (anchor, relative_height) = self.take_embedded_anchor();
            self.push_segment(Segment::EmbeddedObject {
                kind: EmbeddedKind::Diagram,
                part,
                extra_parts,
                preview: None,
                extent: extent.unwrap_or(ZERO_EXTENT),
                prog_id: None,
                name,
                anchor,
                relative_height,
            });
            return;
        }
        let anchor = self.pending_anchor.take();
        let crop = self.pending_srcrect.take();
        let opacity = self.pending_opacity.take();
        let border = self.pending_picture_border.take();
        let inline_descr = self.pending_inline_descr.take();
        let inline_hyperlink = self.pending_inline_hyperlink.take();
        let flip_h = std::mem::take(&mut self.pending_flip_h);
        let flip_v = std::mem::take(&mut self.pending_flip_v);
        let rotation = self.pending_rotation.take();
        match self.pending_embed.take() {
            Some(embed) => match self.media_index.get(&embed) {
                Some(media) => {
                    if let Some(anchor) = anchor {
                        self.push_segment(Segment::AnchoredDrawing {
                            media: *media,
                            extent: extent.unwrap_or(ZERO_EXTENT),
                            anchor: anchor.resolve(),
                            descr: anchor.descr,
                            hyperlink: anchor.hyperlink,
                            relative_height: anchor.relative_height,
                            crop,
                            opacity,
                            border,
                            flip_h,
                            flip_v,
                            rotation,
                            name,
                        });
                        if extra {
                            self.reporter.report(b"drawing");
                        }
                        return;
                    }
                    if extra {
                        self.reporter.report(b"drawing");
                    }
                    self.push_segment(Segment::Drawing {
                        media: *media,
                        extent,
                        descr: inline_descr,
                        hyperlink: inline_hyperlink,
                        crop,
                        opacity,
                        border,
                        flip_h,
                        flip_v,
                        rotation,
                        name,
                    });
                }
                None => self.reporter.report(b"drawing"),
            },
            None if self.drawing_emitted_text_box => {}
            None => self.reporter.report(b"drawing"),
        }
    }

    fn commit_object(&mut self) {
        let object = std::mem::take(&mut self.pending_object);
        let Some(part) = self.resolve_embedded_part_opt(&object.object_rid) else {
            self.reporter.report(b"object");
            return;
        };
        self.embedded_part_names.insert(part.part_name.clone());
        let preview = object
            .preview_rid
            .as_ref()
            .and_then(|rid| self.media_index.get(rid).copied());
        let prog_id = object
            .prog_id
            .filter(|value| !value.is_empty() && value.len() <= 255);
        self.push_segment(Segment::EmbeddedObject {
            kind: EmbeddedKind::OleObject,
            part,
            extra_parts: Vec::new(),
            preview,
            extent: object.extent.unwrap_or(ZERO_EXTENT),
            prog_id,
            name: None,
            anchor: None,
            relative_height: None,
        });
    }

    fn take_embedded_anchor(&mut self) -> (Option<DrawingAnchor>, Option<u32>) {
        let inline_descr = self.pending_inline_descr.take();
        let (result, descr) = match self.pending_anchor.take() {
            Some(pending) => {
                let descr = pending.descr.clone();
                ((Some(pending.resolve()), pending.relative_height), descr)
            }
            None => ((None, None), inline_descr),
        };
        if descr.is_some_and(|text| !text.is_empty()) {
            self.reporter.report_attribute(b"docPr", b"descr");
        }
        result
    }

    fn resolve_embedded_part(&self, relationship_id: &str) -> Option<EmbeddedPart> {
        let rel = self.embedded_index.get(relationship_id)?;
        if relationship_id.is_empty()
            || relationship_id.len() > 255
            || rel.relationship_type.is_empty()
            || rel.relationship_type.len() > 2048
            || rel.part_name.is_empty()
            || rel.part_name.len() > 1024
        {
            return None;
        }
        Some(EmbeddedPart {
            relationship_id: relationship_id.to_owned(),
            relationship_type: rel.relationship_type.clone(),
            part_name: rel.part_name.clone(),
        })
    }

    fn resolve_embedded_part_opt(&self, relationship_id: &Option<String>) -> Option<EmbeddedPart> {
        self.resolve_embedded_part(relationship_id.as_deref()?)
    }

    #[inline(never)]
    fn commit_pict(&mut self) -> Result<(), ImportError> {
        let raw = self.pending_pict_xml.take();
        let names = std::mem::take(&mut self.pending_vml_names);
        let pict = match raw.as_deref() {
            Some(xml) => parse_vml(xml, &mut self.vml_shapetypes),
            None => VmlPict::default(),
        };
        let floating: Vec<bool> = (0..pict.groups.len())
            .map(|group| self.vml_group_floats(&pict, group))
            .collect();
        let mut placed = vec![false; pict.groups.len()];
        let mut segments: Vec<Segment> = Vec::new();
        let mut lifted = false;
        for drawing in &pict.drawings {
            if self.lift_watermark(drawing) {
                lifted = true;
                continue;
            }
            match drawing.group {
                Some(group) if floating[group] => {
                    if !placed[group] {
                        placed[group] = true;
                        if let Some(segment) = self.vml_group_segment(&pict, group)? {
                            segments.push(segment);
                        }
                    }
                }
                _ => {
                    if let Some(segment) = self.vml_segment(drawing)? {
                        segments.push(segment);
                    }
                }
            }
        }
        for (id, blocks) in std::mem::take(&mut self.pending_vml_textboxes) {
            segments.push(Segment::TextBox(TextBox {
                hyperlink: None,
                id,
                anchor: None,
                relative_height: None,
                extent: None,
                fill: None,
                border: None,
                body_properties: vml_text_box_body_properties(None),
                blocks,
                shadow: None,
            }));
        }
        if segments.is_empty() && !lifted {
            if let Some(id) = self.pending_embed.take()
                && let Some(media) = self.media_index.get(&id)
            {
                segments.push(Segment::Drawing {
                    media: *media,
                    extent: None,
                    descr: None,
                    hyperlink: None,
                    crop: None,
                    opacity: None,
                    border: None,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                    name: None,
                });
            }
        }
        self.pending_embed = None;
        let retained = if segments.is_empty() || lifted {
            None
        } else {
            raw.as_deref()
                .and_then(|xml| self.prepare_vml_retention(xml, &segments))
        };
        self.report_vml_names(&names, &segments, lifted, retained.as_ref());
        if segments.is_empty() {
            if names.is_empty() && !lifted {
                self.reporter.report(b"pict");
            }
            return Ok(());
        }
        self.push_segment(Segment::Vml {
            retained: retained.map(Box::new),
            segments,
        });
        Ok(())
    }

    #[inline(never)]
    fn prepare_vml_retention(&self, xml: &str, segments: &[Segment]) -> Option<RetainedVml> {
        let prepared = crate::docs::import::vml_retain::prepare_source(xml, |prefix| {
            self.prefix_uri(prefix).map(<[u8]>::to_vec)
        })?;
        let mut text_boxes = 0_usize;
        let mut media = BTreeSet::new();
        for segment in segments {
            segment_vml_census(segment, &mut text_boxes, &mut media);
        }
        if prepared.pieces.len() != text_boxes + 1 {
            return None;
        }
        let all_drawn = prepared.relationship_ids.iter().all(|id| {
            self.media_index
                .get(id)
                .is_some_and(|media_id| media.contains(media_id))
        });
        all_drawn.then_some(RetainedVml {
            pieces: prepared.pieces,
        })
    }

    #[inline(never)]
    fn report_vml_names(
        &mut self,
        names: &[Vec<u8>],
        segments: &[Segment],
        lifted: bool,
        retained: Option<&RetainedVml>,
    ) {
        if segments.is_empty() || lifted {
            for name in names {
                self.reporter.report(name);
            }
            return;
        }
        let retained_bytes = retained.map(|source| source.pieces.iter().map(String::len).sum());
        for name in names {
            if matches!(
                name.as_slice(),
                b"shapetype" | b"formulas" | b"f" | b"handles" | b"h"
            ) {
                continue;
            }
            self.reporter
                .report_shown_approximately(name, retained_bytes);
        }
    }

    fn vml_group_floats(&self, pict: &VmlPict, group: usize) -> bool {
        let Some(box_) = pict.groups.get(group) else {
            return false;
        };
        if !vml_textbox_is_positioned(&box_.position) {
            return false;
        }
        let has_text = pict
            .drawings
            .iter()
            .any(|drawing| drawing.group == Some(group) && drawing.textbox.is_some());
        !has_text || self.hf_root.is_some() || vml_body_can_float(&box_.wrap, &box_.position)
    }

    #[inline(never)]
    fn vml_group_segment(
        &mut self,
        pict: &VmlPict,
        group: usize,
    ) -> Result<Option<Segment>, ImportError> {
        let box_ = &pict.groups[group];
        let origin = (
            box_.position.left.unwrap_or(0),
            box_.position.top.unwrap_or(0),
        );
        let mut children = Vec::new();
        for drawing in pict.drawings.iter().filter(|d| d.group == Some(group)) {
            if let Some(rid) = &drawing.image_rid {
                let Some(&media) = self.media_index.get(rid) else {
                    self.reporter.report(b"imagedata");
                    continue;
                };
                children.push(GroupChild::Picture(GroupPicture {
                    id: self.next_id()?,
                    media,
                    offset: vml_offset(&drawing.position, origin),
                    extent: vml_extent(&drawing.position),
                    descr: None,
                    crop: None,
                    opacity: None,
                    hyperlink: None,
                    border: None,
                    flip_h: drawing.flip_h,
                    flip_v: drawing.flip_v,
                    rotation: crate::docs::import::vml_map::rotation(drawing.rotation_degrees),
                }));
            } else if let Some(textbox) = &drawing.textbox {
                if self.pending_vml_textboxes.is_empty() {
                    continue;
                }
                let (id, blocks) = self.pending_vml_textboxes.remove(0);
                children.push(GroupChild::TextBox(GroupTextBox {
                    id,
                    offset: vml_offset(&drawing.position, origin),
                    extent: vml_extent(&drawing.position),
                    geometry: ShapeGeometry::Rectangle,
                    preset: None,
                    adjustments: Vec::new(),
                    blocks,
                    fill: vml_fill(&drawing.fill),
                    border: vml_stroke(&drawing.stroke),
                    body_properties: vml_text_box_body_properties(Some(textbox)),
                    hyperlink: None,
                    flip_h: drawing.flip_h,
                    flip_v: drawing.flip_v,
                    rotation: crate::docs::import::vml_map::rotation(drawing.rotation_degrees),
                    shadow: None,
                }));
            } else {
                children.extend(self.vml_shape_children(drawing, Some(origin))?);
            }
        }
        if children.is_empty() {
            return Ok(None);
        }
        let extent = vml_extent(&box_.position);
        let (anchor, relative_height) =
            vml_anchor_from(&box_.position, &box_.wrap, origin.0, origin.1);
        Ok(Some(Segment::Group(WordprocessingGroup {
            hyperlink: None,
            id: self.next_id()?,
            anchor: Some(anchor),
            relative_height,
            extent,
            transform: GroupTransform {
                offset: PointEmu { x_emu: 0, y_emu: 0 },
                extent,
                child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                child_extent: extent,
                flip_h: false,
                flip_v: false,
                rotation: crate::docs::import::vml_map::rotation(box_.rotation_degrees),
            },
            children,
        })))
    }

    fn lift_watermark(&mut self, drawing: &VmlDrawing) -> bool {
        let Some(recognised) = recognise_watermark(drawing) else {
            return false;
        };
        let in_header = self.hf_root == Some(b"hdr");
        if !in_header {
            if !recognised.header_only {
                self.reporter
                    .report_watermark(WatermarkLoss::WrongContainer.reason());
            }
            return false;
        }
        if self.watermark.is_some() {
            self.reporter
                .report_watermark(WatermarkLoss::Duplicate.reason());
            return false;
        }
        let media_index = self.media_index;
        match recognised.into_watermark(|rid| media_index.get(rid).copied()) {
            Ok(watermark) => {
                self.watermark = Some(watermark);
                true
            }
            Err(loss) => {
                self.reporter.report_watermark(loss.reason());
                false
            }
        }
    }

    #[inline(never)]
    fn vml_segment(&mut self, drawing: &VmlDrawing) -> Result<Option<Segment>, ImportError> {
        if let Some(hr) = drawing.hr {
            return Ok(Some(vml_hr_segment(drawing, hr)));
        }
        if let Some(rid) = &drawing.image_rid {
            let Some(&media) = self.media_index.get(rid) else {
                self.reporter.report(b"pict");
                return Ok(None);
            };
            let rotation = crate::docs::import::vml_map::rotation(drawing.rotation_degrees);
            if vml_is_floating(&drawing.position) {
                let (anchor, relative_height) = vml_anchor(drawing);
                return Ok(Some(Segment::AnchoredDrawing {
                    hyperlink: None,
                    media,
                    extent: vml_extent(&drawing.position),
                    anchor,
                    descr: None,
                    relative_height,
                    crop: None,
                    opacity: None,
                    border: None,
                    flip_h: drawing.flip_h,
                    flip_v: drawing.flip_v,
                    rotation,
                    name: None,
                }));
            }
            let extent = (drawing.position.width.is_some_and(|w| w > 0)
                && drawing.position.height.is_some_and(|h| h > 0))
            .then(|| vml_extent(&drawing.position));
            return Ok(Some(Segment::Drawing {
                hyperlink: None,
                media,
                extent,
                descr: None,
                crop: None,
                opacity: None,
                border: None,
                flip_h: drawing.flip_h,
                flip_v: drawing.flip_v,
                rotation,
                name: None,
            }));
        }
        if drawing.textbox.is_some() {
            return Ok(self.vml_textbox_segment(drawing));
        }
        self.vml_shape_segment(drawing)
    }

    fn vml_textbox_segment(&mut self, drawing: &VmlDrawing) -> Option<Segment> {
        if self.pending_vml_textboxes.is_empty() {
            return None;
        }
        let (id, blocks) = self.pending_vml_textboxes.remove(0);
        let body_properties = vml_text_box_body_properties(drawing.textbox.as_ref());
        let positioned = vml_textbox_is_positioned(&drawing.position)
            && (self.hf_root.is_some() || vml_body_can_float(&drawing.wrap, &drawing.position));
        if positioned {
            let (anchor, relative_height) = vml_anchor(drawing);
            Some(Segment::TextBox(TextBox {
                hyperlink: None,
                id,
                anchor: Some(anchor),
                relative_height,
                extent: Some(vml_extent(&drawing.position)),
                fill: vml_fill(&drawing.fill),
                border: vml_stroke(&drawing.stroke),
                body_properties,
                blocks,
                shadow: None,
            }))
        } else {
            Some(Segment::TextBox(TextBox {
                hyperlink: None,
                id,
                anchor: None,
                relative_height: None,
                extent: None,
                fill: vml_fill(&drawing.fill),
                border: vml_stroke(&drawing.stroke),
                body_properties,
                blocks,
                shadow: None,
            }))
        }
    }

    fn vml_shape_segment(&mut self, drawing: &VmlDrawing) -> Result<Option<Segment>, ImportError> {
        let (left, top, extent) = vml_shape_box(drawing);
        let children = self.vml_shape_children(drawing, Some((left, top)))?;
        if children.is_empty() {
            return Ok(None);
        }
        let (anchor, relative_height) = vml_anchor_at(drawing, left, top);
        Ok(Some(Segment::Group(self.vml_group_of(
            anchor,
            relative_height,
            extent,
            children,
        )?)))
    }

    #[inline(never)]
    fn vml_shape_children(
        &mut self,
        drawing: &VmlDrawing,
        origin: Option<(i64, i64)>,
    ) -> Result<Vec<GroupChild>, ImportError> {
        let (left, top, extent) = vml_shape_box(drawing);
        let (origin_x, origin_y) = origin.unwrap_or((left, top));
        let offset = PointEmu {
            x_emu: twip_emu_offset(left - origin_x),
            y_emu: twip_emu_offset(top - origin_y),
        };
        let mut fill = vml_fill(&drawing.fill);
        let mut stroke = vml_stroke(&drawing.stroke);
        let (mut flip_h, mut flip_v) = (drawing.flip_h, drawing.flip_v);
        let mut adjustments = Vec::new();
        let mut preset = None;
        let mut path = None;
        let geometry = match &drawing.kind {
            VmlShapeKind::Rect => ShapeGeometry::Rectangle,
            VmlShapeKind::RoundRect {
                corner_radius_twips,
            } => {
                let shorter = drawing
                    .position
                    .width
                    .zip(drawing.position.height)
                    .map(|(w, h)| w.min(h))
                    .filter(|shorter| *shorter > 0);
                if let (Some(radius), Some(shorter)) = (corner_radius_twips, shorter) {
                    let adj = (radius.saturating_mul(50_000) / shorter).clamp(0, 50_000);
                    adjustments.push(ShapeAdjustment {
                        name: "adj".to_owned(),
                        formula: format!("val {adj}"),
                    });
                }
                ShapeGeometry::RoundRectangle
            }
            VmlShapeKind::Oval => ShapeGeometry::Ellipse,
            VmlShapeKind::Line { from, to } => {
                let (line_h, line_v) = crate::docs::import::vml_map::line_flips(
                    from.unwrap_or((0, 0)),
                    to.unwrap_or((0, 0)),
                );
                flip_h ^= line_h;
                flip_v ^= line_v;
                ShapeGeometry::Line
            }
            VmlShapeKind::Shape { .. } => {
                if let Some(custom) = drawing
                    .geometry
                    .as_ref()
                    .and_then(crate::docs::import::vml_map::custom_geometry)
                {
                    path = Some(custom);
                    ShapeGeometry::Other
                } else if let Some(token) = drawing.preset {
                    preset = Some(token.to_owned());
                    ShapeGeometry::Other
                } else {
                    fill = None;
                    stroke = Some(vml_path_outline(&drawing.fill, &drawing.stroke));
                    ShapeGeometry::Other
                }
            }
        };
        if let Some(stroke) = stroke.as_mut() {
            crate::docs::import::vml_map::apply_stroke_details(stroke, &drawing.stroke, false);
        }
        let rotation = crate::docs::import::vml_map::rotation(drawing.rotation_degrees);
        let mut children = Vec::with_capacity(2);
        if let Some(media) = drawing
            .fill
            .image_rid
            .as_ref()
            .filter(|_| drawing.fill.on)
            .and_then(|rid| self.media_index.get(rid).copied())
        {
            children.push(GroupChild::Picture(GroupPicture {
                id: self.next_id()?,
                media,
                offset,
                extent,
                descr: None,
                crop: None,
                opacity: None,
                hyperlink: None,
                border: None,
                flip_h,
                flip_v,
                rotation,
            }));
            fill = None;
        }
        children.push(GroupChild::Shape(GroupShape {
            hyperlink: None,
            id: self.next_id()?,
            offset,
            extent,
            geometry,
            preset,
            adjustments,
            path,
            fill,
            stroke,
            flip_h,
            flip_v,
            rotation,
            shadow: None,
        }));
        Ok(children)
    }

    fn vml_group_of(
        &mut self,
        anchor: DrawingAnchor,
        relative_height: Option<u32>,
        extent: Extent,
        children: Vec<GroupChild>,
    ) -> Result<WordprocessingGroup, ImportError> {
        Ok(WordprocessingGroup {
            hyperlink: None,
            id: self.next_id()?,
            anchor: Some(anchor),
            relative_height,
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
        })
    }

    fn parse_shd(&mut self, element: &BytesStart<'_>) -> Shading {
        let (shading, degraded) = parse_shading(element);
        if degraded {
            self.reporter.report(b"shd");
        }
        shading
    }

    fn apply_table_edge(&mut self, local: &[u8], element: &BytesStart<'_>) {
        let cell = self.tcpr_depth > 0;
        match self.edge_scope {
            EdgeScope::Borders => match self.build_border_edge(element) {
                Some(edge) if cell => self.tables.set_cell_border(local, edge),
                Some(edge) => self.tables.set_table_border(local, edge),
                None => self
                    .reporter
                    .report(if cell { b"tcBorders" } else { b"tblBorders" }),
            },
            EdgeScope::Margins => {
                if matches!(local, b"insideH" | b"insideV") {
                    return;
                }
                let is_dxa = attribute_value(element, b"type")
                    .map(|kind| kind == "dxa")
                    .unwrap_or(true);
                match twips_attr(element, b"w") {
                    Some(width) if is_dxa => {
                        let width = width.clamp(0, 31_680);
                        if cell {
                            self.tables.set_cell_margin(local, width);
                        } else {
                            self.tables.set_table_margin(local, width);
                        }
                    }
                    _ => self
                        .reporter
                        .report(if cell { b"tcMar" } else { b"tblCellMar" }),
                }
            }
            EdgeScope::ParagraphBorders => match self.build_border_edge(element) {
                Some(edge) => {
                    let borders = &mut self.paragraph_properties.borders;
                    match local {
                        b"top" => borders.top = Some(edge),
                        b"bottom" => borders.bottom = Some(edge),
                        b"start" | b"left" => borders.start = Some(edge),
                        b"end" | b"right" => borders.end = Some(edge),
                        b"between" => borders.between = Some(edge),
                        b"bar" => borders.bar = Some(edge),
                        _ => {}
                    }
                }
                None => self.reporter.report(b"pBdr"),
            },
            EdgeScope::PageBorders => match self.build_border_edge(element) {
                Some(edge) => {
                    if let Some(section) = self.section.as_mut() {
                        match local {
                            b"top" => section.page_border_top = Some(edge),
                            b"bottom" => section.page_border_bottom = Some(edge),
                            b"start" | b"left" => section.page_border_start = Some(edge),
                            b"end" | b"right" => section.page_border_end = Some(edge),
                            _ => {}
                        }
                    }
                }
                None => self.reporter.report(b"pgBorders"),
            },
            EdgeScope::None => {}
        }
    }

    fn section_note_props(&mut self) -> Option<&mut NoteProperties> {
        let scope = self.section_note_scope?;
        let section = self.section.as_mut()?;
        Some(match scope {
            SectionNoteScope::Footnote => &mut section.footnote_props,
            SectionNoteScope::Endnote => &mut section.endnote_props,
        })
    }

    fn apply_tab_stop(&mut self, element: &BytesStart<'_>) {
        let Some(stop) = tab_stop_from(element) else {
            self.reporter.report(b"tab");
            return;
        };
        if self.paragraph_properties.tabs.len() < MAX_TAB_STOPS {
            self.paragraph_properties.tabs.push(stop);
        } else {
            self.reporter.report(b"tab");
        }
    }

    fn build_border_edge(&self, element: &BytesStart<'_>) -> Option<BorderEdge> {
        parse_border_edge(element)
    }

    fn apply_table_look(&mut self, element: &BytesStart<'_>) {
        let flags: [&[u8]; 6] = [
            b"firstRow",
            b"lastRow",
            b"firstColumn",
            b"lastColumn",
            b"noHBand",
            b"noVBand",
        ];
        let mut any_explicit = false;
        for flag in flags {
            if let Some(value) = attribute_value(element, flag) {
                any_explicit = true;
                self.tables.set_table_look_flag(flag, is_true(Some(&value)));
            }
        }
        if any_explicit {
            return;
        }
        if let Some(mask) = attribute_value(element, b"val")
            .and_then(|value| u32::from_str_radix(value.trim_start_matches("0x"), 16).ok())
        {
            self.tables
                .set_table_look_flag(b"firstRow", mask & 0x0020 != 0);
            self.tables
                .set_table_look_flag(b"lastRow", mask & 0x0040 != 0);
            self.tables
                .set_table_look_flag(b"firstColumn", mask & 0x0080 != 0);
            self.tables
                .set_table_look_flag(b"lastColumn", mask & 0x0100 != 0);
            self.tables
                .set_table_look_flag(b"noHBand", mask & 0x0200 != 0);
            self.tables
                .set_table_look_flag(b"noVBand", mask & 0x0400 != 0);
        }
    }

    fn build_section(&mut self, accumulator: SectionAccumulator) -> Result<SectionId, ImportError> {
        let form_protection = accumulator.form_protection;
        let boundary = self.build_section_boundary(accumulator)?;
        let id = boundary.id;
        if let Some(protected) = form_protection {
            self.parsed_defs.form_protection.insert(id, protected);
        }
        self.sections.push(boundary);
        Ok(id)
    }

    fn build_section_boundary(
        &mut self,
        accumulator: SectionAccumulator,
    ) -> Result<SectionBoundary, ImportError> {
        let id = SectionId::new(self.next_id()?);
        let page_size = PageSize {
            width_twips: accumulator.page_width.unwrap_or(12_240).clamp(1, 31_680),
            height_twips: accumulator.page_height.unwrap_or(15_840).clamp(1, 31_680),
        };
        let page_margins = PageMargins {
            top_twips: accumulator.margin_top.unwrap_or(1_440).clamp(0, 31_680),
            bottom_twips: accumulator.margin_bottom.unwrap_or(1_440).clamp(0, 31_680),
            start_twips: accumulator.margin_start.unwrap_or(1_440).clamp(0, 31_680),
            end_twips: accumulator.margin_end.unwrap_or(1_440).clamp(0, 31_680),
            header_twips: accumulator.margin_header.map(|v| v.clamp(0, 31_680)),
            footer_twips: accumulator.margin_footer.map(|v| v.clamp(0, 31_680)),
            gutter_twips: accumulator.margin_gutter.map(|v| v.clamp(0, 31_680)),
        };
        let columns = SectionColumns {
            count: accumulator.columns.unwrap_or(1).clamp(1, 64),
            space_twips: accumulator.column_space.map(|v| v.clamp(0, 31_680)),
            separator: accumulator.column_separator,
            equal_width: accumulator.column_equal_width,
            columns: accumulator.column_defs,
        };
        let page_numbering = PageNumbering {
            format: accumulator.page_number_format,
            start: accumulator.page_number_start.map(|v| v.clamp(0, 1_000_000)),
        };
        let doc_grid = DocGrid {
            grid_type: accumulator.doc_grid_type,
            line_pitch: accumulator.doc_grid_line_pitch.map(|v| v.clamp(0, 31_680)),
            char_space: accumulator.doc_grid_char_space.map(|v| v.clamp(0, 31_680)),
        };
        let paper_source = PaperSource {
            first: accumulator.paper_first.map(|v| v.clamp(0, 32_767)),
            other: accumulator.paper_other.map(|v| v.clamp(0, 32_767)),
        };
        let page_borders = PageBorders {
            display: accumulator.page_border_display,
            offset_from: accumulator.page_border_offset,
            top: accumulator.page_border_top,
            bottom: accumulator.page_border_bottom,
            start: accumulator.page_border_start,
            end: accumulator.page_border_end,
        };
        let line_numbering = LineNumbering {
            count_by: accumulator.line_count_by.map(|v| v.clamp(0, 32_767)),
            start: accumulator.line_start.map(|v| v.clamp(0, 32_767)),
            distance: accumulator.line_distance.map(|v| v.clamp(0, 31_680)),
            restart: accumulator.line_restart,
        };
        let clamp_note = |mut props: NoteProperties| -> NoteProperties {
            props.number_start = props.number_start.map(|v| v.clamp(0, 1_000_000));
            props
        };
        Ok(SectionBoundary {
            id,
            page_size,
            page_margins,
            columns,
            headers: accumulator.headers,
            footers: accumulator.footers,
            section_type: accumulator.section_type,
            title_page: accumulator.title_page,
            vertical_alignment: accumulator.vertical_alignment,
            page_numbering,
            doc_grid,
            orientation: accumulator.orientation,
            paper_source,
            page_borders,
            line_numbering,
            watermark: None,
            footnote_props: clamp_note(accumulator.footnote_props),
            endnote_props: clamp_note(accumulator.endnote_props),
            text_direction: accumulator.text_direction,
            bidi: accumulator.bidi,
            section_change: accumulator.section_change,
        })
    }

    fn enter_textbox(&mut self) -> Result<(), ImportError> {
        let node_id = self.next_id()?;
        self.open_textboxes += 1;
        let depth = self.open_textboxes;
        self.push_frame(FrameKind::TextBox, node_id, depth, SdtProperties::default());
        Ok(())
    }

    fn enter_sdt_block(&mut self) -> Result<(), ImportError> {
        let node_id = self.next_id()?;
        let properties = self.pending_block_sdt_props.pop().unwrap_or_default();
        self.push_frame(FrameKind::BlockSdt, node_id, 0, properties);
        Ok(())
    }

    fn push_frame(
        &mut self,
        kind: FrameKind,
        node_id: NodeId,
        depth: u32,
        sdt_properties: SdtProperties,
    ) {
        let frame = ContentFrame {
            kind,
            node_id,
            sdt_properties,
            depth,
            paragraph_open: std::mem::take(&mut self.paragraph_open),
            paragraph_id: self.paragraph_id.take(),
            paragraph_properties: std::mem::take(&mut self.paragraph_properties),
            ppr_depth: std::mem::take(&mut self.ppr_depth),
            numpr_depth: std::mem::take(&mut self.numpr_depth),
            pending_num_id: self.pending_num_id.take(),
            pending_ilvl: std::mem::take(&mut self.pending_ilvl),
            run_open: std::mem::take(&mut self.run_open),
            run_properties: std::mem::take(&mut self.run_properties),
            rpr_depth: std::mem::take(&mut self.rpr_depth),
            in_text: std::mem::take(&mut self.in_text),
            text_buffer: std::mem::take(&mut self.text_buffer),
            drawing_depth: std::mem::take(&mut self.drawing_depth),
            blipfill_depth: std::mem::take(&mut self.blipfill_depth),
            pending_embed: self.pending_embed.take(),
            pending_extent: self.pending_extent.take(),
            pending_srcrect: self.pending_srcrect.take(),
            pending_opacity: self.pending_opacity.take(),
            pending_inline_descr: self.pending_inline_descr.take(),
            pending_object_name: self.pending_object_name.take(),
            pending_flip_h: std::mem::take(&mut self.pending_flip_h),
            pending_flip_v: std::mem::take(&mut self.pending_flip_v),
            pending_rotation: self.pending_rotation.take(),
            drawing_extra: std::mem::take(&mut self.drawing_extra),
            drawing_emitted_text_box: std::mem::take(&mut self.drawing_emitted_text_box),
            pict_depth: std::mem::take(&mut self.pict_depth),
            pending_vml_names: std::mem::take(&mut self.pending_vml_names),
            pending_graphic: std::mem::take(&mut self.pending_graphic),
            pending_anchor: self.pending_anchor.take(),
            object_depth: std::mem::take(&mut self.object_depth),
            pending_object: std::mem::take(&mut self.pending_object),
            group_stack: std::mem::take(&mut self.group_stack),
            pending_shape: self.pending_shape.take(),
            pending_group: self.pending_group.take(),
            pending_alt_chunk: self.pending_alt_chunk.take(),
            hyperlink: self.hyperlink.take(),
            hyperlink_depth: std::mem::take(&mut self.hyperlink_depth),
            field: self.field.take(),
            field_depth: std::mem::take(&mut self.field_depth),
            open_field_range: match kind {
                FrameKind::TextBox => self.open_field_range.take(),
                FrameKind::BlockSdt => None,
            },
            in_instr: std::mem::take(&mut self.in_instr),
            ruby_annotation_depth: std::mem::take(&mut self.ruby_annotation_depth),
            instr_buffer: std::mem::take(&mut self.instr_buffer),
            revisions: std::mem::take(&mut self.revisions),
            suppressed_revision_depth: std::mem::take(&mut self.suppressed_revision_depth),
            wrapper_order: std::mem::take(&mut self.wrapper_order),
            tables: std::mem::take(&mut self.tables),
            tcpr_depth: std::mem::take(&mut self.tcpr_depth),
            tblpr_depth: std::mem::take(&mut self.tblpr_depth),
            trpr_depth: std::mem::take(&mut self.trpr_depth),
            pr_change_depth: std::mem::take(&mut self.pr_change_depth),
            edge_scope: std::mem::replace(&mut self.edge_scope, EdgeScope::None),
            in_tabs: std::mem::take(&mut self.in_tabs),
            mark_rpr_depth: std::mem::take(&mut self.mark_rpr_depth),
            mark_rpr_seen: std::mem::take(&mut self.mark_rpr_seen),
            mark_run_properties: std::mem::take(&mut self.mark_run_properties),
            suppressed_tbl_depth: std::mem::take(&mut self.suppressed_tbl_depth),
            sdts: std::mem::take(&mut self.sdts),
            sdt_scopes: std::mem::take(&mut self.sdt_scopes),
            pending_block_sdt_props: std::mem::take(&mut self.pending_block_sdt_props),
            sdt_prop_depth: std::mem::take(&mut self.sdt_prop_depth),
            segments: std::mem::take(&mut self.segments),
            blocks: std::mem::take(&mut self.blocks),
        };
        self.frames.push(frame);
    }

    fn exit_frame(&mut self) -> Result<(), ImportError> {
        if matches!(
            self.frames.last().map(|frame| frame.kind),
            Some(FrameKind::TextBox)
        ) {
            self.balance_open_field_range()?;
        }
        if self.paragraph_open {
            self.finish_paragraph()?;
        }
        let blocks = std::mem::take(&mut self.blocks);
        let Some(frame) = self.frames.pop() else {
            return Ok(());
        };
        self.paragraph_open = frame.paragraph_open;
        self.paragraph_id = frame.paragraph_id;
        self.paragraph_properties = frame.paragraph_properties;
        self.ppr_depth = frame.ppr_depth;
        self.numpr_depth = frame.numpr_depth;
        self.pending_num_id = frame.pending_num_id;
        self.pending_ilvl = frame.pending_ilvl;
        self.run_open = frame.run_open;
        self.run_properties = frame.run_properties;
        self.rpr_depth = frame.rpr_depth;
        self.in_text = frame.in_text;
        self.text_buffer = frame.text_buffer;
        self.drawing_depth = frame.drawing_depth;
        self.blipfill_depth = frame.blipfill_depth;
        self.pending_embed = frame.pending_embed;
        self.pending_extent = frame.pending_extent;
        self.pending_srcrect = frame.pending_srcrect;
        self.pending_opacity = frame.pending_opacity;
        self.pending_inline_descr = frame.pending_inline_descr;
        self.pending_object_name = frame.pending_object_name;
        self.pending_flip_h = frame.pending_flip_h;
        self.pending_flip_v = frame.pending_flip_v;
        self.pending_rotation = frame.pending_rotation;
        self.drawing_extra = frame.drawing_extra;
        self.drawing_emitted_text_box = frame.drawing_emitted_text_box;
        self.pict_depth = frame.pict_depth;
        self.pending_vml_names = frame.pending_vml_names;
        self.pending_graphic = frame.pending_graphic;
        self.pending_anchor = frame.pending_anchor;
        self.object_depth = frame.object_depth;
        self.pending_object = frame.pending_object;
        self.group_stack = frame.group_stack;
        self.pending_shape = frame.pending_shape;
        self.pending_group = frame.pending_group;
        self.pending_alt_chunk = frame.pending_alt_chunk;
        self.hyperlink = frame.hyperlink;
        self.hyperlink_depth = frame.hyperlink_depth;
        self.field = frame.field;
        self.field_depth = frame.field_depth;
        if matches!(frame.kind, FrameKind::TextBox) {
            self.open_field_range = frame.open_field_range;
        }
        self.in_instr = frame.in_instr;
        self.ruby_annotation_depth = frame.ruby_annotation_depth;
        self.instr_buffer = frame.instr_buffer;
        self.revisions = frame.revisions;
        self.suppressed_revision_depth = frame.suppressed_revision_depth;
        self.wrapper_order = frame.wrapper_order;
        self.tables = frame.tables;
        self.tcpr_depth = frame.tcpr_depth;
        self.tblpr_depth = frame.tblpr_depth;
        self.trpr_depth = frame.trpr_depth;
        self.pr_change_depth = frame.pr_change_depth;
        self.edge_scope = frame.edge_scope;
        self.in_tabs = frame.in_tabs;
        self.mark_rpr_depth = frame.mark_rpr_depth;
        self.mark_rpr_seen = frame.mark_rpr_seen;
        self.mark_run_properties = frame.mark_run_properties;
        self.suppressed_tbl_depth = frame.suppressed_tbl_depth;
        self.sdts = frame.sdts;
        self.sdt_scopes = frame.sdt_scopes;
        self.pending_block_sdt_props = frame.pending_block_sdt_props;
        self.sdt_prop_depth = frame.sdt_prop_depth;
        self.segments = frame.segments;
        self.blocks = frame.blocks;
        match frame.kind {
            FrameKind::TextBox => {
                self.open_textboxes = self.open_textboxes.saturating_sub(1);
                if blocks.is_empty() || frame.depth > MAX_TEXTBOX_DEPTH {
                    self.reporter.report(b"txbxContent");
                } else if let Some(shape) = self.pending_shape.as_mut() {
                    shape.textbox_blocks = Some(blocks);
                } else if self.pict_depth > 0 {
                    self.pending_vml_textboxes.push((frame.node_id, blocks));
                } else {
                    self.push_segment(Segment::TextBox(TextBox {
                        hyperlink: None,
                        id: frame.node_id,
                        anchor: None,
                        relative_height: None,
                        extent: None,
                        fill: None,
                        border: None,
                        body_properties: vml_text_box_body_properties(None),
                        blocks,
                        shadow: None,
                    }));
                }
            }
            FrameKind::BlockSdt => {
                if blocks.is_empty() {
                    self.reporter.report(b"sdtContent");
                } else {
                    let block = BlockNode::Sdt(Box::new(BlockSdt {
                        id: frame.node_id,
                        properties: frame.sdt_properties,
                        blocks,
                    }));
                    if let Some(returned) = self.tables.push_block(block) {
                        self.blocks.push(returned);
                    }
                }
            }
        }
        Ok(())
    }

    fn open_note(&mut self, element: &BytesStart<'_>) -> Result<(), ImportError> {
        self.close_note()?;
        let is_content = attribute_value(element, b"type")
            .map(|kind| kind == "normal")
            .unwrap_or(true);
        if !is_content {
            self.skip_note = true;
            self.skip_note_customised = false;
            return Ok(());
        }
        self.skip_note = false;
        let source_id = attribute_value(element, b"id").unwrap_or_default();
        let node_id = self.next_id()?;
        let meta = CommentMeta {
            author: attribute_value(element, b"author").filter(|v| !v.is_empty() && v.len() <= 255),
            date: attribute_value(element, b"date").filter(|v| !v.is_empty() && v.len() <= 64),
            initials: attribute_value(element, b"initials")
                .filter(|v| !v.is_empty() && v.len() <= 255),
        };
        self.current_note = Some((source_id, node_id, meta));
        self.in_body = true;
        self.blocks.clear();
        Ok(())
    }

    fn close_note(&mut self) -> Result<(), ImportError> {
        if !self.skip_note && self.current_note.is_some() {
            self.finish_container()?;
        }
        self.suppressed_tbl_depth = 0;
        self.bookmark_ids.clear();
        self.open_field_range = None;
        self.sdt_depth = 0;
        self.sdt_scopes.clear();
        self.sdt_prop_depth = 0;
        self.pending_block_sdt_props.clear();
        self.in_body = false;
        if let Some((source_id, node_id, meta)) = self.current_note.take() {
            let blocks = std::mem::take(&mut self.blocks);
            self.notes.push((source_id, node_id, meta, blocks));
        }
        if self.skip_note && self.skip_note_customised {
            self.reporter.report(self.note_container.unwrap_or(b"note"));
        }
        self.skip_note = false;
        self.skip_note_customised = false;
        Ok(())
    }

    fn push_segment(&mut self, segment: Segment) {
        match self.wrapper_order.last() {
            Some(WrapperKind::Field) => {
                if let Some(field) = self.field.as_mut() {
                    field.segments.push(segment);
                    return;
                }
            }
            Some(WrapperKind::Hyperlink) => {
                if let Some(hyperlink) = self.hyperlink.as_mut() {
                    hyperlink.segments.push(segment);
                    return;
                }
            }
            Some(WrapperKind::Revision) => {
                if let Some(revision) = self.revisions.last_mut() {
                    revision.segments.push(segment);
                    return;
                }
            }
            Some(WrapperKind::Sdt) => {
                if let Some(sdt) = self.sdts.last_mut() {
                    sdt.segments.push(segment);
                    return;
                }
            }
            None => {}
        }
        self.segments.push(segment);
    }

    fn ffdata_child(&mut self, local: &[u8], element: &BytesStart<'_>) {
        let mut unhandled = false;
        if let Some(field) = self.field.as_mut()
            && let Some(form) = field.form.as_mut()
        {
            match local {
                b"name" => form.name = ffdata_string(element),
                b"enabled" => {
                    form.enabled = Some(is_true(attribute_value(element, b"val").as_deref()));
                }
                b"calcOnExit" => {
                    form.calc_on_exit = Some(is_true(attribute_value(element, b"val").as_deref()));
                }
                b"helpText" => form.help_text = ffdata_string(element),
                b"statusText" => form.status_text = ffdata_string(element),
                b"entryMacro" => form.entry_macro = ffdata_string(element),
                b"exitMacro" => form.exit_macro = ffdata_string(element),
                b"textInput" => {
                    form.kind = Some(FormFieldKind::TextInput(FormTextInput::default()));
                }
                b"checkBox" => {
                    form.kind = Some(FormFieldKind::CheckBox(FormCheckBox::default()));
                }
                b"ddList" => {
                    form.kind = Some(FormFieldKind::DropDown(FormDropDown::default()));
                }
                b"type" => {
                    if let Some(FormFieldKind::TextInput(text)) = form.kind.as_mut() {
                        text.text_type = ffdata_text_type(element);
                    } else {
                        unhandled = true;
                    }
                }
                b"maxLength" => {
                    if let Some(FormFieldKind::TextInput(text)) = form.kind.as_mut() {
                        text.max_length = ffdata_u32(element);
                    } else {
                        unhandled = true;
                    }
                }
                b"format" => {
                    if let Some(FormFieldKind::TextInput(text)) = form.kind.as_mut() {
                        text.format = ffdata_string(element);
                    } else {
                        unhandled = true;
                    }
                }
                b"size" => {
                    if let Some(FormFieldKind::CheckBox(check)) = form.kind.as_mut() {
                        check.size = ffdata_u32(element).map(FormCheckBoxSize::Explicit);
                    } else {
                        unhandled = true;
                    }
                }
                b"sizeAuto" => {
                    if let Some(FormFieldKind::CheckBox(check)) = form.kind.as_mut() {
                        if is_true(attribute_value(element, b"val").as_deref()) {
                            check.size = Some(FormCheckBoxSize::Auto);
                        }
                    } else {
                        unhandled = true;
                    }
                }
                b"checked" => {
                    if let Some(FormFieldKind::CheckBox(check)) = form.kind.as_mut() {
                        check.checked = Some(is_true(attribute_value(element, b"val").as_deref()));
                    } else {
                        unhandled = true;
                    }
                }
                b"result" => {
                    if let Some(FormFieldKind::DropDown(list)) = form.kind.as_mut() {
                        list.result = ffdata_u32(element);
                    } else {
                        unhandled = true;
                    }
                }
                b"listEntry" => {
                    if let Some(FormFieldKind::DropDown(list)) = form.kind.as_mut() {
                        if let Some(value) = ffdata_string(element)
                            && list.entries.len() < MAX_FORM_FIELD_ENTRIES
                        {
                            list.entries.push(value);
                        } else {
                            unhandled = true;
                        }
                    } else {
                        unhandled = true;
                    }
                }
                b"default" => match form.kind.as_mut() {
                    Some(FormFieldKind::TextInput(text)) => text.default = ffdata_string(element),
                    Some(FormFieldKind::CheckBox(check)) => {
                        check.default = Some(is_true(attribute_value(element, b"val").as_deref()));
                    }
                    _ => unhandled = true,
                },
                _ => unhandled = true,
            }
        }
        if unhandled {
            self.reporter.report(local);
        }
    }

    fn begin_field(&mut self) {
        self.field_depth += 1;
        if self.field_depth == 1 && self.field.is_none() {
            self.field = Some(FieldAccumulator {
                instruction: String::new(),
                in_result: false,
                simple: false,
                segments: Vec::new(),
                form: None,
                update: FieldUpdateState::default(),
            });
            self.wrapper_order.push(WrapperKind::Field);
        } else {
            self.reporter.report(b"fldChar");
        }
    }

    fn open_simple_field(&mut self, element: &BytesStart<'_>) {
        self.field_depth += 1;
        if self.field_depth == 1 && self.field.is_none() {
            let instruction = attribute_value(element, b"instr").unwrap_or_default();
            self.field = Some(FieldAccumulator {
                instruction,
                in_result: true,
                simple: true,
                segments: Vec::new(),
                form: None,
                update: field_update_state(element),
            });
            self.wrapper_order.push(WrapperKind::Field);
        } else {
            self.reporter.report(b"fldSimple");
        }
    }

    fn separate_field(&mut self) {
        if self.field_depth == 1
            && let Some(field) = self.field.as_mut()
        {
            field.in_result = true;
        }
    }

    fn merge_field_update(&mut self, update: FieldUpdateState) {
        if self.field_depth > 1 {
            return;
        }
        if let Some(field) = self.field.as_mut() {
            field.update.merge(update);
            return;
        }
        if update.is_empty() {
            return;
        }
        if let Some((range, _)) = self.open_field_range
            && let Some(definition) = self.parsed_defs.field_ranges.get_mut(&range)
        {
            definition.update.merge(update);
            return;
        }
        self.reporter.report(b"fldChar");
    }

    fn close_field(&mut self) {
        if self.field_depth == 1 {
            self.commit_field();
        } else if self.field_depth == 0 {
            match self.open_field_range.take() {
                Some((field, _)) => self.push_segment(Segment::FieldRangeEnd { field }),
                None => self.reporter.report(b"fldChar"),
            }
            return;
        }
        self.field_depth = self.field_depth.saturating_sub(1);
    }

    fn commit_field(&mut self) {
        if let Some(field) = self.field.take() {
            self.pop_wrapper(WrapperKind::Field);
            let result_fits = segments_are_field_leaves(&field.segments);
            if field.instruction.is_empty()
                || field.instruction.len() > MAX_FIELD_INSTRUCTION_BYTES
                || !result_fits
            {
                self.reporter.report(if field.simple {
                    b"fldSimple"
                } else {
                    b"fldChar"
                });
                for segment in field.segments {
                    self.push_segment(segment);
                }
            } else {
                let children = normalize_segments(field.segments);
                let form = match field.form {
                    Some(builder) => match builder.kind {
                        Some(kind) => Some(FormFieldData {
                            name: builder.name,
                            enabled: builder.enabled,
                            calc_on_exit: builder.calc_on_exit,
                            help_text: builder.help_text,
                            status_text: builder.status_text,
                            entry_macro: builder.entry_macro,
                            exit_macro: builder.exit_macro,
                            kind,
                        }),
                        None => {
                            self.reporter.report(b"ffData");
                            None
                        }
                    },
                    None => None,
                };
                self.push_segment(Segment::Field {
                    instruction: field.instruction,
                    children,
                    form,
                    update: field.update,
                });
            }
        }
    }

    fn commit_hyperlink(&mut self) {
        if let Some(accumulator) = self.hyperlink.take() {
            self.pop_wrapper(WrapperKind::Hyperlink);
            let children = normalize_segments(accumulator.segments);
            if children.is_empty() {
                self.reporter.report(b"hyperlink");
            } else {
                self.push_segment(Segment::Hyperlink {
                    target: accumulator.target,
                    tooltip: accumulator.tooltip,
                    history: accumulator.history,
                    children,
                });
            }
        }
    }

    fn top_wrapper_is_revision(&self) -> bool {
        matches!(self.wrapper_order.last(), Some(WrapperKind::Revision))
    }

    fn begin_run_prop_change(&mut self, element: &BytesStart<'_>) {
        let meta = PropChangeMeta::from_element(element);
        let mark = self.rpr_depth == 0;
        let saved = if mark {
            std::mem::take(&mut self.mark_run_properties)
        } else {
            std::mem::take(&mut self.run_properties)
        };
        self.prop_change
            .push(PropChangeCapture::Run { meta, saved, mark });
    }

    fn prop_change_top_matches(&self, local: &[u8]) -> bool {
        matches!(
            (local, self.prop_change.last()),
            (b"rPrChange", Some(PropChangeCapture::Run { .. }))
                | (b"pPrChange", Some(PropChangeCapture::Paragraph { .. }))
                | (b"tblPrChange", Some(PropChangeCapture::Table { .. }))
                | (b"trPrChange", Some(PropChangeCapture::Row { .. }))
                | (b"tcPrChange", Some(PropChangeCapture::Cell { .. }))
                | (b"tblGridChange", Some(PropChangeCapture::Grid { .. }))
        )
    }

    fn finish_prop_change(&mut self) {
        let Some(capture) = self.prop_change.pop() else {
            return;
        };
        match capture {
            PropChangeCapture::Run { meta, saved, mark } => {
                let slot = if mark {
                    &mut self.mark_run_properties
                } else {
                    &mut self.run_properties
                };
                let prior = std::mem::replace(slot, saved);
                slot.prop_change = Some(Box::new(meta.into_change(prior)));
            }
            PropChangeCapture::Paragraph { meta, saved } => {
                let prior = std::mem::replace(&mut self.paragraph_properties, saved);
                self.paragraph_properties.prop_change = Some(Box::new(meta.into_change(prior)));
            }
            PropChangeCapture::Table { meta, saved } => {
                if let Some(prior) = self.tables.take_table_properties() {
                    let mut restored = saved;
                    restored.prop_change = Some(meta.into_change(prior));
                    self.tables.set_table_properties(restored);
                }
            }
            PropChangeCapture::Row { meta, saved } => {
                if let Some(prior) = self.tables.take_row_properties() {
                    let mut restored = saved;
                    restored.prop_change = Some(meta.into_change(prior));
                    self.tables.set_row_properties(restored);
                }
            }
            PropChangeCapture::Cell { meta, saved } => {
                if let Some(prior) = self.tables.take_cell_properties() {
                    let mut restored = saved;
                    restored.prop_change = Some(meta.into_change(prior));
                    self.tables.set_cell_properties(restored);
                }
            }
            PropChangeCapture::Grid { meta, saved } => {
                if let Some(prior) = self.tables.take_grid() {
                    self.tables.set_grid(saved);
                    self.tables.set_grid_change(meta.into_change(prior));
                }
            }
        }
    }

    fn open_revision(&mut self, local: &[u8], element: &BytesStart<'_>) {
        let kind = match local {
            b"ins" => RevisionKind::Insertion,
            b"del" => RevisionKind::Deletion,
            b"moveFrom" => RevisionKind::MoveFrom,
            _ => RevisionKind::MoveTo,
        };
        self.revisions.push(RevisionAccumulator {
            kind,
            author: attribute_value(element, b"author")
                .filter(|value| !value.is_empty() && value.len() <= 255),
            date: attribute_value(element, b"date")
                .filter(|value| !value.is_empty() && value.len() <= 64),
            revision_id: attribute_value(element, b"id")
                .filter(|value| !value.is_empty() && value.len() <= 64),
            segments: Vec::new(),
        });
        self.wrapper_order.push(WrapperKind::Revision);
    }

    fn commit_revision(&mut self) {
        if let Some(accumulator) = self.revisions.pop() {
            self.pop_wrapper(WrapperKind::Revision);
            let children = normalize_segments(accumulator.segments);
            if children.is_empty() {
                self.reporter.report(match accumulator.kind {
                    RevisionKind::Insertion => b"ins",
                    RevisionKind::Deletion => b"del",
                    RevisionKind::MoveFrom => b"moveFrom",
                    RevisionKind::MoveTo => b"moveTo",
                });
            } else {
                self.push_segment(Segment::Revision {
                    kind: accumulator.kind,
                    author: accumulator.author,
                    date: accumulator.date,
                    revision_id: accumulator.revision_id,
                    children,
                });
            }
        }
    }

    fn pop_wrapper(&mut self, expected: WrapperKind) {
        debug_assert_eq!(self.wrapper_order.last(), Some(&expected));
        if self.wrapper_order.last() == Some(&expected) {
            self.wrapper_order.pop();
        }
    }

    fn drain_wrappers_above(&mut self, kind: WrapperKind) {
        if !self.wrapper_order.contains(&kind) {
            return;
        }
        while self.wrapper_order.last() != Some(&kind) {
            let before = self.wrapper_order.len();
            let _ = self.commit_top_wrapper(false);
            if self.wrapper_order.len() == before {
                self.wrapper_order.pop();
            }
        }
    }

    fn commit_top_wrapper(&mut self, at_paragraph_end: bool) -> Result<(), ImportError> {
        match self.wrapper_order.last() {
            Some(WrapperKind::Field) if at_paragraph_end => self.promote_field_to_range()?,
            Some(WrapperKind::Field) => self.commit_field(),
            Some(WrapperKind::Hyperlink) => self.commit_hyperlink(),
            Some(WrapperKind::Revision) => self.commit_revision(),
            Some(WrapperKind::Sdt) => self.commit_sdt(),
            None => {}
        }
        Ok(())
    }

    fn promote_field_to_range(&mut self) -> Result<(), ImportError> {
        let promotable = self.field.as_ref().is_some_and(|field| {
            !field.simple
                && field.form.is_none()
                && !field.instruction.is_empty()
                && field.instruction.len() <= MAX_FIELD_INSTRUCTION_BYTES
        }) && self.open_field_range.is_none();
        if !promotable {
            if self.field.is_some() {
                self.reporter.report(b"fldChar");
            }
            self.commit_field();
            return Ok(());
        }
        let Some(field) = self.field.take() else {
            return Ok(());
        };
        self.pop_wrapper(WrapperKind::Field);
        let range = FieldRangeId::new(self.next_id()?);
        let kind = FieldKind::parse(&field.instruction);
        self.parsed_defs.field_ranges.insert(
            range,
            FieldRange {
                instruction: field.instruction,
                kind,
                update: field.update,
            },
        );
        self.push_segment(Segment::FieldRangeStart { field: range });
        for segment in field.segments {
            self.push_segment(segment);
        }
        self.open_field_range = Some((range, self.tables.in_cell()));
        Ok(())
    }

    fn balance_open_field_range(&mut self) -> Result<(), ImportError> {
        let Some((field, in_cell)) = self.open_field_range.take() else {
            return Ok(());
        };
        self.reporter.report(b"fldChar");
        if self.paragraph_open {
            self.push_segment(Segment::FieldRangeEnd { field });
            return Ok(());
        }
        let id = self.next_id()?;
        let marker = InlineNode::FieldRangeEnd(FieldRangeEnd { id, field });
        let last = if in_cell {
            self.tables.last_cell_paragraph_mut()
        } else {
            last_paragraph_mut(&mut self.blocks)
        };
        if let Some(paragraph) = last {
            paragraph.inlines.push(marker);
            return Ok(());
        }
        let paragraph_id = self.next_id()?;
        let block = BlockNode::Paragraph(Paragraph {
            id: paragraph_id,
            properties: ParagraphProperties::default().into(),
            inlines: vec![marker],
        });
        if in_cell {
            if let Some(returned) = self.tables.push_block(block) {
                self.blocks.push(returned);
            }
        } else {
            self.blocks.push(block);
        }
        Ok(())
    }

    fn finish_container(&mut self) -> Result<(), ImportError> {
        while !self.frames.is_empty() {
            self.exit_frame()?;
        }
        self.balance_open_field_range()?;
        if self.paragraph_open {
            self.finish_paragraph()?;
        }
        let roots = self.tables.flush_open(&mut *self.ids)?;
        self.blocks.extend(roots);
        Ok(())
    }

    fn commit_sdt(&mut self) {
        if let Some(accumulator) = self.sdts.pop() {
            self.pop_wrapper(WrapperKind::Sdt);
            let children = normalize_segments(accumulator.segments);
            if children.is_empty() {
                self.reporter.report(b"sdt");
            } else {
                self.push_segment(Segment::Sdt {
                    properties: accumulator.properties,
                    children,
                });
            }
        }
    }

    fn decide_sdt_scope(&self) -> SdtScope {
        if self.sdt_depth >= MAX_SDT_DEPTH {
            return SdtScope::Passthrough;
        }
        if self.paragraph_open
            && !self.run_open
            && self.sdt_prop_depth == 0
            && self.drawing_depth == 0
            && self.pict_depth == 0
        {
            return SdtScope::Inline;
        }
        if self.in_body
            && !self.paragraph_open
            && !self.run_open
            && self.ppr_depth == 0
            && self.rpr_depth == 0
            && self.sdt_prop_depth == 0
            && (!self.tables.is_active() || self.tables.in_cell())
        {
            return SdtScope::Block;
        }
        SdtScope::Passthrough
    }

    fn current_sdt_properties(&mut self) -> Option<&mut SdtProperties> {
        match self.sdt_scopes.last()? {
            SdtScope::Inline => self
                .sdts
                .last_mut()
                .map(|accumulator| &mut accumulator.properties),
            SdtScope::Block => self.pending_block_sdt_props.last_mut(),
            SdtScope::Passthrough => None,
        }
    }

    fn current_sdt_data(&mut self) -> Option<&mut SdtControlData> {
        self.current_sdt_properties()?.data.as_mut()
    }

    fn sdt_bounded_value(
        &mut self,
        element: &BytesStart<'_>,
        local: &[u8],
        max: usize,
    ) -> Option<String> {
        match attribute_value(element, b"val") {
            Some(value) if !value.is_empty() && value.len() <= max => Some(value),
            Some(_) => {
                self.reporter.report(local);
                None
            }
            None => None,
        }
    }

    fn drawing_doc_pr(&mut self, element: &BytesStart<'_>) {
        self.capture_drawing_descr(element);
        self.pending_object_name = Some(self.read_object_name(element, b"docPr"));
    }

    fn read_object_name(&mut self, element: &BytesStart<'_>, local: &[u8]) -> ObjectName {
        let mut read = |attribute: &[u8]| match attribute_value(element, attribute) {
            Some(value) if value.is_empty() => None,
            Some(value) if value.len() <= MAX_OBJECT_NAME_BYTES => Some(value),
            Some(_) => {
                self.reporter.report_attribute(local, attribute);
                None
            }
            None => None,
        };
        ObjectName {
            name: read(b"name"),
            title: read(b"title"),
            inner_name: None,
            inner_title: None,
            locks: ObjectLocks::default(),
        }
    }

    fn route_locks(&mut self, local: &[u8], element: &BytesStart<'_>) -> bool {
        let shape_open = self.pending_shape.is_some();
        let groups = self.group_stack.len();
        enum Target {
            Frame,
            PendingObject,
            Shape,
            NestedGroup,
        }
        let target = match local {
            b"graphicFrameLocks" if groups == 0 && !shape_open => Target::Frame,
            b"picLocks" | b"spLocks" if shape_open => Target::Shape,
            b"picLocks" if groups == 0 => Target::PendingObject,
            b"grpSpLocks" if groups > 1 && !shape_open => Target::NestedGroup,
            b"grpSpLocks" if groups == 1 && !shape_open => Target::PendingObject,
            _ => return false,
        };
        let flags = self.read_lock_flags(local, element);
        let pending = || ObjectName::default();
        match target {
            Target::Frame => {
                let name = self.pending_object_name.get_or_insert_with(pending);
                name.locks.frame = name.locks.frame.union(flags);
            }
            Target::PendingObject => {
                let name = self.pending_object_name.get_or_insert_with(pending);
                name.locks.object = name.locks.object.union(flags);
            }
            Target::Shape => {
                if let Some(shape) = self.pending_shape.as_mut() {
                    shape.object_name.locks.object = shape.object_name.locks.object.union(flags);
                }
            }
            Target::NestedGroup => {
                if let Some(group) = self.group_stack.last_mut() {
                    group.object_name.locks.object = group.object_name.locks.object.union(flags);
                }
            }
        }
        true
    }

    fn read_lock_flags(&mut self, local: &[u8], element: &BytesStart<'_>) -> LockFlags {
        let mut flags = LockFlags::default();
        for attribute in element.attributes().flatten() {
            let key = attribute.key.local_name();
            let key = key.as_ref();
            if attribute.key.as_ref().starts_with(b"xmlns") {
                continue;
            }
            let value = std::str::from_utf8(attribute.value.as_ref()).ok();
            let belongs = LockElement::from_local_name(local).is_some_and(|kind| kind.carries(key));
            match flags.flag_mut(key) {
                Some(flag) if belongs => {
                    *flag = crate::docs::import::properties::is_true(value);
                }
                _ => self.reporter.report_attribute(local, key),
            }
        }
        flags
    }

    fn merge_object_name(first: Option<ObjectName>, second: ObjectName) -> ObjectName {
        let mut merged = first.unwrap_or_default();
        merged.locks.frame = merged.locks.frame.union(second.locks.frame);
        merged.locks.object = merged.locks.object.union(second.locks.object);
        for (kept, inner, other) in [
            (&mut merged.name, &mut merged.inner_name, second.name),
            (&mut merged.title, &mut merged.inner_title, second.title),
        ] {
            match (kept.as_ref(), other) {
                (None, other) => *kept = other,
                (Some(kept), Some(other)) if *kept != other => *inner = Some(other),
                _ => {}
            }
        }
        merged
    }

    fn record_object_name(&mut self, id: NodeId, name: Option<ObjectName>, generic: &str) {
        if let Some(name) = name
            .map(|name| name.without_generic(generic))
            .filter(|name| !name.is_empty())
        {
            self.parsed_defs.object_names.insert(id, name);
        }
    }

    fn drawing_descr_captured(&self) -> bool {
        self.pending_inline_descr.is_some()
            || self
                .pending_anchor
                .as_ref()
                .is_some_and(|anchor| anchor.descr.is_some())
    }

    fn capture_drawing_descr(&mut self, element: &BytesStart<'_>) {
        match attribute_value(element, b"descr") {
            Some(descr) if descr.is_empty() => {}
            Some(descr) if descr.len() <= MAX_DESCR_BYTES => {
                if let Some(anchor) = self.pending_anchor.as_mut() {
                    anchor.descr = Some(descr);
                } else {
                    self.pending_inline_descr = Some(descr);
                }
            }
            Some(_) => self.drawing_extra = true,
            None => {}
        }
    }

    fn resolve_hyperlink_target(
        &self,
        element: &BytesStart<'_>,
    ) -> Option<(HyperlinkTarget, Option<String>)> {
        let tooltip = attribute_value(element, b"tooltip")
            .filter(|value| !value.is_empty() && value.len() <= 255);
        if let Some(relationship_id) = attribute_value(element, b"id") {
            let url = self.hyperlink_rels.get(&relationship_id)?;
            if url.is_empty() || url.len() > 2048 {
                return None;
            }
            let anchor = attribute_value(element, b"anchor")
                .filter(|value| !value.is_empty() && value.len() <= 255);
            return Some((
                HyperlinkTarget::External(ExternalTarget {
                    url: url.clone(),
                    anchor,
                }),
                tooltip,
            ));
        }
        let anchor = attribute_value(element, b"anchor")?;
        if anchor.is_empty() || anchor.len() > 255 {
            return None;
        }
        Some((
            HyperlinkTarget::Internal(InternalTarget { anchor }),
            tooltip,
        ))
    }

    fn finish_paragraph(&mut self) -> Result<(), ImportError> {
        self.paragraph_open = false;
        self.ppr_depth = 0;
        self.run_open = false;
        while !self.wrapper_order.is_empty() {
            let before = self.wrapper_order.len();
            self.commit_top_wrapper(true)?;
            if self.wrapper_order.len() == before {
                self.wrapper_order.pop();
            }
        }
        self.hyperlink_depth = 0;
        self.field_depth = 0;
        while matches!(self.sdt_scopes.last(), Some(SdtScope::Inline)) {
            self.sdt_scopes.pop();
            self.sdt_depth = self.sdt_depth.saturating_sub(1);
        }
        self.suppressed_revision_depth = 0;
        self.in_instr = false;
        self.instr_buffer.clear();
        self.drawing_depth = 0;
        self.blipfill_depth = 0;
        self.pict_depth = 0;
        self.ruby_annotation_depth = 0;
        self.in_tabs = false;
        self.mark_rpr_depth = 0;
        if std::mem::take(&mut self.mark_rpr_seen) {
            let only_the_revision = self.paragraph_properties.mark_revision.is_some()
                && self.mark_run_properties == RunProperties::default();
            let properties = std::mem::take(&mut self.mark_run_properties);
            if !only_the_revision {
                self.paragraph_properties.mark_run = Some(Box::new(properties));
            }
        }
        if self.edge_scope == EdgeScope::ParagraphBorders {
            self.edge_scope = EdgeScope::None;
        }
        let paragraph_id = self
            .paragraph_id
            .take()
            .expect("paragraph id was allocated");
        let normalized = normalize_segments(std::mem::take(&mut self.segments));
        let mut inlines = Vec::with_capacity(normalized.len());
        for segment in normalized {
            self.extend_inline(segment, &mut inlines)?;
        }
        let block = BlockNode::Paragraph(Paragraph {
            id: paragraph_id,
            properties: std::mem::take(&mut self.paragraph_properties).into(),
            inlines,
        });
        if let Some(returned) = self.tables.push_block(block) {
            self.blocks.push(returned);
        }
        Ok(())
    }

    #[inline(never)]
    fn extend_inline(
        &mut self,
        segment: Segment,
        inlines: &mut Vec<InlineNode>,
    ) -> Result<(), ImportError> {
        let Segment::Vml { retained, segments } = segment else {
            inlines.push(self.segment_to_inline(segment)?);
            return Ok(());
        };
        let first = inlines.len();
        for member in segments {
            self.extend_inline(member, inlines)?;
        }
        let Some(retained) = retained else {
            return Ok(());
        };
        let members: Vec<&InlineNode> = inlines[first..].iter().collect();
        let Some(lead) = members.first().map(|node| node.id()) else {
            return Ok(());
        };
        let mut text_boxes = Vec::new();
        for member in &members {
            collect_text_box_ids(member, &mut text_boxes);
        }
        text_boxes.sort_unstable();
        if text_boxes.len() + 1 != retained.pieces.len() {
            return Ok(());
        }
        let entry = LegacyVml {
            source: retained.pieces,
            members: members.iter().map(|node| node.id()).collect(),
            text_boxes,
            fingerprint: legacy_vml_fingerprint(&members),
        };
        self.parsed_defs.legacy_vml.insert(lead, entry);
        Ok(())
    }

    fn segment_to_inline(&mut self, segment: Segment) -> Result<InlineNode, ImportError> {
        match segment {
            Segment::Run { properties, text } => {
                let id = self.next_id()?;
                Ok(InlineNode::Run(Run {
                    id,
                    properties: properties.into(),
                    text,
                }))
            }
            Segment::Tab => {
                let id = self.next_id()?;
                Ok(InlineNode::Tab(Tab { id }))
            }
            Segment::Break(kind) => {
                let id = self.next_id()?;
                Ok(InlineNode::Break(Break { id, kind }))
            }
            Segment::Drawing {
                media,
                extent,
                descr,
                crop,
                opacity,
                border,
                flip_h,
                flip_v,
                rotation,
                hyperlink,
                name,
            } => {
                let id = self.next_id()?;
                self.record_object_name(id, name, ObjectName::GENERIC_PICTURE);
                Ok(InlineNode::Drawing(Box::new(Drawing {
                    hyperlink,
                    opacity,
                    id,
                    media,
                    extent,
                    descr,
                    crop,
                    border,
                    flip_h,
                    flip_v,
                    rotation,
                })))
            }
            Segment::AnchoredDrawing {
                media,
                extent,
                anchor,
                descr,
                relative_height,
                crop,
                opacity,
                border,
                flip_h,
                flip_v,
                rotation,
                hyperlink,
                name,
            } => {
                let id = self.next_id()?;
                self.record_object_name(id, name, ObjectName::GENERIC_PICTURE);
                Ok(InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
                    hyperlink,
                    opacity,
                    id,
                    media,
                    extent,
                    anchor,
                    descr,
                    relative_height,
                    crop,
                    border,
                    flip_h,
                    flip_v,
                    rotation,
                })))
            }
            Segment::EmbeddedObject {
                kind,
                part,
                extra_parts,
                preview,
                extent,
                prog_id,
                name,
                anchor,
                relative_height,
            } => {
                let id = self.next_id()?;
                self.record_object_name(id, name, ObjectName::GENERIC_OBJECT);
                Ok(InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
                    id,
                    kind,
                    part,
                    extra_parts,
                    preview,
                    extent,
                    prog_id,
                    anchor,
                    relative_height,
                })))
            }
            Segment::Hyperlink {
                target,
                tooltip,
                history,
                children,
            } => {
                let id = self.next_id()?;
                let mut inlines = Vec::with_capacity(children.len());
                for child in children {
                    self.extend_inline(child, &mut inlines)?;
                }
                Ok(InlineNode::Hyperlink(Box::new(Hyperlink {
                    id,
                    target,
                    tooltip,
                    inlines,
                    history,
                })))
            }
            Segment::Field {
                instruction,
                children,
                form,
                update,
            } => {
                let id = self.next_id()?;
                let mut inlines = Vec::with_capacity(children.len());
                for child in children {
                    self.extend_inline(child, &mut inlines)?;
                }
                let kind = FieldKind::parse(&instruction);
                Ok(InlineNode::Field(Box::new(Field {
                    id,
                    instruction,
                    kind,
                    inlines,
                    form,
                    update,
                })))
            }
            Segment::Math {
                omml,
                text,
                expression,
            } => {
                let id = self.next_id()?;
                Ok(InlineNode::Math(Box::new(Math {
                    id,
                    omml,
                    text,
                    expression,
                })))
            }
            Segment::Symbol {
                font,
                char,
                properties,
            } => {
                let id = self.next_id()?;
                Ok(InlineNode::Symbol(Box::new(Symbol {
                    id,
                    font,
                    char,
                    properties: properties.into(),
                })))
            }
            Segment::HorizontalRule {
                align,
                width_permille,
                thickness_emu,
                color,
            } => {
                let id = self.next_id()?;
                Ok(InlineNode::HorizontalRule(HorizontalRule {
                    id,
                    align,
                    width_permille,
                    thickness_emu,
                    color,
                }))
            }
            Segment::NoBreakHyphen => {
                let id = self.next_id()?;
                Ok(InlineNode::NoBreakHyphen(NoBreakHyphen { id }))
            }
            Segment::SoftHyphen => {
                let id = self.next_id()?;
                Ok(InlineNode::SoftHyphen(SoftHyphen { id }))
            }
            Segment::PositionalTab {
                alignment,
                relative_to,
                leader,
            } => {
                let id = self.next_id()?;
                Ok(InlineNode::PositionalTab(PositionalTab {
                    id,
                    alignment,
                    relative_to,
                    leader,
                }))
            }
            Segment::TextBox(text_box) => Ok(InlineNode::TextBox(Box::new(text_box))),
            Segment::Group(group) => Ok(InlineNode::Group(Box::new(group))),
            Segment::Vml { .. } => Err(ImportError::MalformedXml),
            Segment::NoteReference { kind, note } => {
                let id = self.next_id()?;
                Ok(InlineNode::NoteReference(NoteReference { id, kind, note }))
            }
            Segment::NoteNumberMark { kind, properties } => {
                let id = self.next_id()?;
                Ok(InlineNode::NoteNumberMark(NoteNumberMark {
                    id,
                    kind,
                    properties: properties.into(),
                }))
            }
            Segment::CommentReference { comment } => {
                let id = self.next_id()?;
                Ok(InlineNode::CommentReference(CommentReference {
                    id,
                    comment,
                }))
            }
            Segment::CommentRangeStart { comment } => {
                let id = self.next_id()?;
                Ok(InlineNode::CommentRangeStart(CommentRangeStart {
                    id,
                    comment,
                }))
            }
            Segment::CommentRangeEnd { comment } => {
                let id = self.next_id()?;
                Ok(InlineNode::CommentRangeEnd(CommentRangeEnd { id, comment }))
            }
            Segment::Revision {
                kind,
                author,
                date,
                revision_id,
                children,
            } => {
                let id = self.next_id()?;
                let mut inlines = Vec::with_capacity(children.len());
                for child in children {
                    self.extend_inline(child, &mut inlines)?;
                }
                Ok(InlineNode::Revision(Box::new(Revision {
                    id,
                    kind,
                    author,
                    date,
                    revision_id,
                    editor_group: None,
                    inlines,
                })))
            }
            Segment::BookmarkStart { bookmark } => {
                let id = self.next_id()?;
                Ok(InlineNode::BookmarkStart(BookmarkStart { id, bookmark }))
            }
            Segment::FieldRangeStart { field } => {
                let id = self.next_id()?;
                Ok(InlineNode::FieldRangeStart(FieldRangeStart { id, field }))
            }
            Segment::FieldRangeEnd { field } => {
                let id = self.next_id()?;
                Ok(InlineNode::FieldRangeEnd(FieldRangeEnd { id, field }))
            }
            Segment::BookmarkEnd { bookmark } => {
                let id = self.next_id()?;
                Ok(InlineNode::BookmarkEnd(BookmarkEnd { id, bookmark }))
            }
            Segment::MoveRangeStart {
                kind,
                move_id,
                name,
                author,
                date,
            } => {
                let id = self.next_id()?;
                Ok(InlineNode::MoveRangeStart(Box::new(MoveRangeStart {
                    id,
                    kind,
                    move_id,
                    name,
                    author,
                    date,
                })))
            }
            Segment::MoveRangeEnd { kind, move_id } => {
                let id = self.next_id()?;
                Ok(InlineNode::MoveRangeEnd(MoveRangeEnd { id, kind, move_id }))
            }
            Segment::Sdt {
                properties,
                children,
            } => {
                let id = self.next_id()?;
                let mut inlines = Vec::with_capacity(children.len());
                for child in children {
                    self.extend_inline(child, &mut inlines)?;
                }
                Ok(InlineNode::Sdt(Box::new(InlineSdt {
                    id,
                    properties,
                    inlines,
                })))
            }
        }
    }
}

fn sdt_lock(value: &str) -> Option<SdtLock> {
    Some(match value {
        "unlocked" => SdtLock::Unlocked,
        "sdtLocked" => SdtLock::SdtLocked,
        "contentLocked" => SdtLock::ContentLocked,
        "sdtContentLocked" => SdtLock::SdtContentLocked,
        _ => return None,
    })
}

fn sdt_checkbox_symbol(element: &BytesStart<'_>) -> Option<SdtCheckboxSymbol> {
    let val = attribute_value(element, b"val").filter(|v| !v.is_empty() && v.len() <= 8)?;
    let font = attribute_value(element, b"font").filter(|v| !v.is_empty() && v.len() <= 64);
    Some(SdtCheckboxSymbol { val, font })
}

fn sdt_control_kind(local: &[u8]) -> Option<SdtControlKind> {
    Some(match local {
        b"richText" => SdtControlKind::RichText,
        b"text" => SdtControlKind::PlainText,
        b"comboBox" => SdtControlKind::ComboBox,
        b"dropDownList" => SdtControlKind::DropDownList,
        b"date" => SdtControlKind::Date,
        b"picture" => SdtControlKind::Picture,
        b"checkbox" => SdtControlKind::Checkbox,
        b"group" => SdtControlKind::Group,
        b"repeatingSection" => SdtControlKind::RepeatingSection,
        b"citation" => SdtControlKind::Citation,
        b"bibliography" => SdtControlKind::Bibliography,
        _ => return None,
    })
}

fn header_footer_kind(kind: Option<&str>) -> HeaderFooterKind {
    match kind {
        Some("first") => HeaderFooterKind::First,
        Some("even") => HeaderFooterKind::Even,
        _ => HeaderFooterKind::Default,
    }
}

fn attr_i32(element: &BytesStart<'_>, name: &[u8]) -> Option<i32> {
    attribute_value(element, name).and_then(|value| value.parse().ok())
}

fn table_alignment(element: &BytesStart<'_>) -> Option<Alignment> {
    match attribute_value(element, b"val").as_deref() {
        Some("start" | "left") => Some(Alignment::Start),
        Some("center") => Some(Alignment::Center),
        Some("end" | "right") => Some(Alignment::End),
        _ => None,
    }
}

fn attr_i64(element: &BytesStart<'_>, name: &[u8]) -> Option<i64> {
    attribute_value(element, name).and_then(|value| value.parse().ok())
}

fn cell_merge_annotation(value: Option<&str>) -> Option<CellMergeAnnotation> {
    match value {
        Some("cont") => Some(CellMergeAnnotation::Cont),
        Some("rest") => Some(CellMergeAnnotation::Rest),
        _ => None,
    }
}

pub(crate) fn parse_dash_style(token: &str) -> Option<DashStyle> {
    Some(match token {
        "solid" => DashStyle::Solid,
        "dot" => DashStyle::Dot,
        "dash" => DashStyle::Dash,
        "lgDash" => DashStyle::LargeDash,
        "dashDot" => DashStyle::DashDot,
        "lgDashDot" => DashStyle::LargeDashDot,
        "lgDashDotDot" => DashStyle::LargeDashDotDot,
        "sysDash" => DashStyle::SystemDash,
        "sysDot" => DashStyle::SystemDot,
        "sysDashDot" => DashStyle::SystemDashDot,
        "sysDashDotDot" => DashStyle::SystemDashDotDot,
        _ => return None,
    })
}

fn preset_color(token: &str) -> Option<[u8; 4]> {
    let rgb: [u8; 3] = match token {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "gray" | "grey" => [128, 128, 128],
        "dkGray" | "dkGrey" | "darkGray" | "darkGrey" => [169, 169, 169],
        "ltGray" | "ltGrey" | "lightGray" | "lightGrey" => [211, 211, 211],
        "silver" => [192, 192, 192],
        "dimGray" | "dimGrey" => [105, 105, 105],
        "red" => [255, 0, 0],
        "green" => [0, 128, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "navy" => [0, 0, 128],
        _ => return None,
    };
    Some([rgb[0], rgb[1], rgb[2], 255])
}

fn parse_line_end(element: &BytesStart<'_>) -> LineEnd {
    let kind = match attribute_value(element, b"type").as_deref() {
        Some("triangle") => LineEndKind::Triangle,
        Some("stealth") => LineEndKind::Stealth,
        Some("diamond") => LineEndKind::Diamond,
        Some("oval") => LineEndKind::Oval,
        Some("arrow") => LineEndKind::Arrow,
        _ => LineEndKind::None,
    };
    LineEnd {
        kind,
        width: attribute_value(element, b"w")
            .as_deref()
            .and_then(parse_line_end_size),
        length: attribute_value(element, b"len")
            .as_deref()
            .and_then(parse_line_end_size),
    }
}

fn parse_line_end_size(token: &str) -> Option<LineEndSize> {
    Some(match token {
        "sm" => LineEndSize::Small,
        "med" => LineEndSize::Medium,
        "lg" => LineEndSize::Large,
        _ => return None,
    })
}

fn table_float_position(element: &BytesStart<'_>) -> TableFloatPosition {
    let anchor = |name: &[u8]| match attribute_value(element, name).as_deref() {
        Some("text") => Some(TableAnchor::Text),
        Some("margin") => Some(TableAnchor::Margin),
        Some("page") => Some(TableAnchor::Page),
        _ => None,
    };
    let x_spec = match attribute_value(element, b"tblpXSpec").as_deref() {
        Some("left") => Some(TableXAlign::Left),
        Some("center") => Some(TableXAlign::Center),
        Some("right") => Some(TableXAlign::Right),
        Some("inside") => Some(TableXAlign::Inside),
        Some("outside") => Some(TableXAlign::Outside),
        _ => None,
    };
    let y_spec = match attribute_value(element, b"tblpYSpec").as_deref() {
        Some("inline") => Some(TableYAlign::Inline),
        Some("top") => Some(TableYAlign::Top),
        Some("center") => Some(TableYAlign::Center),
        Some("bottom") => Some(TableYAlign::Bottom),
        Some("inside") => Some(TableYAlign::Inside),
        Some("outside") => Some(TableYAlign::Outside),
        _ => None,
    };
    let signed = |name: &[u8]| twips_attr(element, name).map(|v| v.clamp(-31_680, 31_680));
    let from_text = |name: &[u8]| twips_attr(element, name).map(|v| v.clamp(0, 31_680));
    TableFloatPosition {
        horz_anchor: anchor(b"horzAnchor"),
        vert_anchor: anchor(b"vertAnchor"),
        tbl_px_twips: signed(b"tblpX"),
        tbl_py_twips: signed(b"tblpY"),
        x_spec,
        y_spec,
        left_from_text_twips: from_text(b"leftFromText"),
        right_from_text_twips: from_text(b"rightFromText"),
        top_from_text_twips: from_text(b"topFromText"),
        bottom_from_text_twips: from_text(b"bottomFromText"),
    }
}

fn parse_cnf_style(element: &BytesStart<'_>) -> CnfStyle {
    let mut cnf = CnfStyle::default();
    let flags: [(&[u8], &mut bool); 12] = [
        (b"firstRow", &mut cnf.first_row),
        (b"lastRow", &mut cnf.last_row),
        (b"firstColumn", &mut cnf.first_column),
        (b"lastColumn", &mut cnf.last_column),
        (b"oddVBand", &mut cnf.odd_v_band),
        (b"evenVBand", &mut cnf.even_v_band),
        (b"oddHBand", &mut cnf.odd_h_band),
        (b"evenHBand", &mut cnf.even_h_band),
        (b"firstRowFirstColumn", &mut cnf.first_row_first_column),
        (b"firstRowLastColumn", &mut cnf.first_row_last_column),
        (b"lastRowFirstColumn", &mut cnf.last_row_first_column),
        (b"lastRowLastColumn", &mut cnf.last_row_last_column),
    ];
    let bits: Option<Vec<bool>> = attribute_value(element, b"val")
        .map(|val| val.chars().map(|c| c == '1').collect())
        .filter(|bits: &Vec<bool>| bits.len() == 12);
    for (index, (attr, slot)) in flags.into_iter().enumerate() {
        if let Some(bits) = &bits {
            *slot = bits[index];
        }
        if let Some(value) = attribute_value(element, attr) {
            *slot = is_true(Some(&value));
        }
    }
    cnf
}

fn is_math_root(local: &[u8]) -> bool {
    matches!(local, b"oMath" | b"oMathPara")
}

fn ffdata_string(element: &BytesStart<'_>) -> Option<String> {
    attribute_value(element, b"val").filter(|value| value.len() <= MAX_FORM_FIELD_STRING_BYTES)
}

fn ffdata_u32(element: &BytesStart<'_>) -> Option<u32> {
    attribute_value(element, b"val").and_then(|value| value.parse().ok())
}

fn ffdata_text_type(element: &BytesStart<'_>) -> Option<FormTextType> {
    match attribute_value(element, b"val").as_deref() {
        Some("regular") => Some(FormTextType::Regular),
        Some("number") => Some(FormTextType::Number),
        Some("date") => Some(FormTextType::Date),
        Some("currentTime") => Some(FormTextType::CurrentTime),
        Some("currentDate") => Some(FormTextType::CurrentDate),
        Some("calculated") => Some(FormTextType::Calculation),
        _ => None,
    }
}

fn horizontal_anchor(value: Option<&str>) -> Option<HorizontalAnchor> {
    Some(match value? {
        "page" => HorizontalAnchor::Page,
        "margin" => HorizontalAnchor::Margin,
        "column" => HorizontalAnchor::Column,
        "character" => HorizontalAnchor::Character,
        "leftMargin" => HorizontalAnchor::LeftMargin,
        "rightMargin" => HorizontalAnchor::RightMargin,
        "insideMargin" => HorizontalAnchor::InsideMargin,
        "outsideMargin" => HorizontalAnchor::OutsideMargin,
        _ => return None,
    })
}

fn vertical_anchor(value: Option<&str>) -> Option<VerticalAnchor> {
    Some(match value? {
        "page" => VerticalAnchor::Page,
        "margin" => VerticalAnchor::Margin,
        "paragraph" => VerticalAnchor::Paragraph,
        "line" => VerticalAnchor::Line,
        "topMargin" => VerticalAnchor::TopMargin,
        "bottomMargin" => VerticalAnchor::BottomMargin,
        "insideMargin" => VerticalAnchor::InsideMargin,
        "outsideMargin" => VerticalAnchor::OutsideMargin,
        _ => return None,
    })
}

fn horizontal_align(value: &str) -> Option<HorizontalAlign> {
    Some(match value {
        "left" => HorizontalAlign::Left,
        "center" => HorizontalAlign::Center,
        "right" => HorizontalAlign::Right,
        "inside" => HorizontalAlign::Inside,
        "outside" => HorizontalAlign::Outside,
        _ => return None,
    })
}

fn vertical_align(value: &str) -> Option<VerticalAlign> {
    Some(match value {
        "top" => VerticalAlign::Top,
        "center" => VerticalAlign::Center,
        "bottom" => VerticalAlign::Bottom,
        "inside" => VerticalAlign::Inside,
        "outside" => VerticalAlign::Outside,
        _ => return None,
    })
}

fn wrap_mode(local: &[u8]) -> WrapMode {
    match local {
        b"wrapSquare" => WrapMode::Square,
        b"wrapTight" => WrapMode::Tight,
        b"wrapThrough" => WrapMode::Through,
        b"wrapTopAndBottom" => WrapMode::TopAndBottom,
        _ => WrapMode::None,
    }
}

fn wrap_side(value: &str) -> Option<WrapSide> {
    Some(match value {
        "bothSides" => WrapSide::BothSides,
        "left" => WrapSide::Left,
        "right" => WrapSide::Right,
        "largest" => WrapSide::Largest,
        _ => return None,
    })
}

fn resolve_palette(scheme: &ColorScheme) -> [[u8; 4]; 12] {
    [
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
    ]
}

fn resolve_scheme_color(color: &SchemeColor) -> [u8; 4] {
    match color {
        SchemeColor::Srgb(rgb) => [rgb.r, rgb.g, rgb.b, 255],
        SchemeColor::System(sys) => match sys.last_color {
            Some(rgb) => [rgb.r, rgb.g, rgb.b, 255],
            None => match sys.value.as_str() {
                "window" | "background" | "btnFace" | "menu" | "3dLight" => [255, 255, 255, 255],
                _ => [0, 0, 0, 255],
            },
        },
    }
}

fn scheme_slot_index(name: &str) -> Option<usize> {
    Some(match name {
        "dk1" | "tx1" => 0,
        "lt1" | "bg1" => 1,
        "dk2" | "tx2" => 2,
        "lt2" | "bg2" => 3,
        "accent1" => 4,
        "accent2" => 5,
        "accent3" => 6,
        "accent4" => 7,
        "accent5" => 8,
        "accent6" => 9,
        "hlink" => 10,
        "folHlink" => 11,
        _ => return None,
    })
}

fn parse_percent(value: &str) -> Option<f32> {
    let value = value.trim();
    if let Some(pct) = value.strip_suffix('%') {
        pct.trim().parse::<f32>().ok().map(|v| v / 100.0)
    } else {
        value.parse::<f32>().ok().map(|v| v / 100_000.0)
    }
}

fn parse_drawing_percentage(value: &str) -> Option<u32> {
    let value = value.trim();
    if let Some(percent) = value.strip_suffix('%') {
        let percent = percent.trim().parse::<f64>().ok()?;
        if !percent.is_finite() || percent < 0.0 {
            return None;
        }
        let scaled = (percent * 1_000.0).round();
        (scaled <= f64::from(u32::MAX)).then_some(scaled as u32)
    } else {
        value.parse::<u32>().ok()
    }
}

fn fold_color(color: &PendingColor) -> Rgba {
    let mut rgb = [
        f32::from(color.base[0]),
        f32::from(color.base[1]),
        f32::from(color.base[2]),
    ];
    if let Some(m) = color.lum_mod {
        for c in &mut rgb {
            *c *= m;
        }
    }
    if let Some(o) = color.lum_off {
        for c in &mut rgb {
            *c += o * 255.0;
        }
    }
    if let Some(t) = color.tint {
        let t = t.clamp(0.0, 1.0);
        for c in &mut rgb {
            *c = *c * t + 255.0 * (1.0 - t);
        }
    }
    if let Some(s) = color.shade {
        let s = s.clamp(0.0, 1.0);
        for c in &mut rgb {
            *c *= s;
        }
    }
    let clamp = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    let a = color
        .alpha
        .map_or(color.base[3], |a| clamp(a.clamp(0.0, 1.0) * 255.0));
    Rgba {
        r: clamp(rgb[0]),
        g: clamp(rgb[1]),
        b: clamp(rgb[2]),
        a,
    }
}

fn is_drawing_scaffolding(local: &[u8]) -> bool {
    matches!(
        local,
        b"inline"
            | b"anchor"
            | b"simplePos"
            | b"positionH"
            | b"positionV"
            | b"posOffset"
            | b"align"
            | b"wrapNone"
            | b"wrapSquare"
            | b"wrapTight"
            | b"wrapThrough"
            | b"wrapTopAndBottom"
            | b"wrapPolygon"
            | b"start"
            | b"lineTo"
            | b"docPr"
            | b"graphic"
            | b"graphicData"
            | b"pic"
            | b"nvPicPr"
            | b"cNvPr"
            | b"cNvPicPr"
            | b"cNvSpPr"
            | b"cNvCnPr"
            | b"cNvGrpSpPr"
            | b"txbx"
            | b"hlinkClick"
            | b"spPr"
            | b"xfrm"
            | b"off"
            | b"ext"
            | b"prstGeom"
            | b"avLst"
            | b"ln"
            | b"noFill"
            | b"solidFill"
            | b"gsLst"
            | b"srgbClr"
            | b"stretch"
            | b"fillRect"
            | b"srcRect"
            | b"blipFill"
            | b"blip"
            | b"extLst"
            | b"svgBlip"
    )
}

fn is_object_scaffolding(local: &[u8]) -> bool {
    matches!(
        local,
        b"shape"
            | b"shapetype"
            | b"stroke"
            | b"fill"
            | b"path"
            | b"formulas"
            | b"f"
            | b"lock"
            | b"shadow"
            | b"textpath"
            | b"handles"
            | b"h"
            | b"wrap"
    )
}

fn segments_are_field_leaves(segments: &[Segment]) -> bool {
    segments.iter().all(|segment| match segment {
        Segment::Hyperlink { .. } | Segment::Field { .. } => false,
        Segment::Revision { children, .. } | Segment::Sdt { children, .. } => {
            segments_are_field_leaves(children)
        }
        _ => true,
    })
}

fn normalize_segments(segments: Vec<Segment>) -> Vec<Segment> {
    let mut normalized: Vec<Segment> = Vec::with_capacity(segments.len());
    for segment in segments {
        match segment {
            Segment::Run { text, .. } if text.is_empty() => {}
            Segment::Run { properties, text } => {
                let mut parts = text.split('\t').peekable();
                while let Some(part) = parts.next() {
                    if !part.is_empty() {
                        push_normalized_run(&mut normalized, properties.clone(), part.to_owned());
                    }
                    if parts.peek().is_some() {
                        normalized.push(Segment::Tab);
                    }
                }
            }
            other => normalized.push(other),
        }
    }
    normalized
}

fn push_normalized_run(normalized: &mut Vec<Segment>, properties: RunProperties, text: String) {
    if let Some(Segment::Run {
        properties: previous_properties,
        text: previous_text,
    }) = normalized.last_mut()
        && *previous_properties == properties
    {
        previous_text.push_str(&text);
    } else {
        normalized.push(Segment::Run { properties, text });
    }
}

const EMU_PER_TWIP: i64 = 635;

fn vml_text_box_body_properties(
    textbox: Option<&crate::docs::import::vml::VmlTextbox>,
) -> TextBoxBodyProperties {
    let default = TextBoxInsets::DEFAULT_VERTICAL_EMU;
    let inset = |index: usize| {
        textbox
            .and_then(|value| value.inset_twips[index])
            .map(twip_emu_i32)
            .unwrap_or(default)
    };
    let vertical_anchor = match textbox.and_then(|value| value.vertical_anchor) {
        Some(VmlTextAnchor::Middle) => TextBoxVerticalAnchor::Center,
        Some(VmlTextAnchor::Bottom) => TextBoxVerticalAnchor::Bottom,
        Some(VmlTextAnchor::Top) | None => TextBoxVerticalAnchor::Top,
    };
    let auto_fit = if textbox.is_some_and(|value| value.fit_shape_to_text) {
        TextBoxAutoFit::Shape
    } else {
        TextBoxAutoFit::None
    };
    TextBoxBodyProperties {
        insets: TextBoxInsets {
            left_emu: inset(0),
            top_emu: inset(1),
            right_emu: inset(2),
            bottom_emu: inset(3),
        },
        vertical_anchor,
        auto_fit,
        ..TextBoxBodyProperties::default()
    }
}

fn twip_emu_i32(twips: i64) -> i32 {
    twips
        .saturating_mul(EMU_PER_TWIP)
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn twip_emu_len(twips: i64) -> i64 {
    twips.saturating_mul(EMU_PER_TWIP).clamp(0, MAX_EMU)
}

fn twip_emu_offset(twips: i64) -> i64 {
    twips.saturating_mul(EMU_PER_TWIP).clamp(-MAX_EMU, MAX_EMU)
}

fn vml_extent(position: &VmlPosition) -> Extent {
    Extent {
        width_emu: twip_emu_len(position.width.unwrap_or(0)),
        height_emu: twip_emu_len(position.height.unwrap_or(0)),
    }
}

fn vml_offset(position: &VmlPosition, origin: (i64, i64)) -> PointEmu {
    PointEmu {
        x_emu: twip_emu_offset(position.left.unwrap_or(0) - origin.0),
        y_emu: twip_emu_offset(position.top.unwrap_or(0) - origin.1),
    }
}

fn vml_shape_box(drawing: &VmlDrawing) -> (i64, i64, Extent) {
    if let VmlShapeKind::Line { from, to } = &drawing.kind {
        let (fx, fy) = from.unwrap_or((0, 0));
        let (tx, ty) = to.unwrap_or((0, 0));
        return (
            fx.min(tx),
            fy.min(ty),
            Extent {
                width_emu: twip_emu_len((fx - tx).abs()),
                height_emu: twip_emu_len((fy - ty).abs()),
            },
        );
    }
    (
        drawing.position.left.unwrap_or(0),
        drawing.position.top.unwrap_or(0),
        vml_extent(&drawing.position),
    )
}

fn collect_text_box_ids(node: &InlineNode, out: &mut Vec<NodeId>) {
    fn children(list: &[GroupChild], out: &mut Vec<NodeId>) {
        for child in list {
            match child {
                GroupChild::TextBox(text_box) => out.push(text_box.id),
                GroupChild::Group(group) => children(&group.children, out),
                GroupChild::Picture(_) | GroupChild::Shape(_) => {}
            }
        }
    }
    match node {
        InlineNode::TextBox(text_box) => out.push(text_box.id),
        InlineNode::Group(group) => children(&group.children, out),
        _ => {}
    }
}

#[derive(Clone, Debug)]
struct RetainedVml {
    pieces: Vec<String>,
}

fn segment_vml_census(segment: &Segment, text_boxes: &mut usize, media: &mut BTreeSet<MediaId>) {
    fn children(list: &[GroupChild], text_boxes: &mut usize, media: &mut BTreeSet<MediaId>) {
        for child in list {
            match child {
                GroupChild::TextBox(_) => *text_boxes += 1,
                GroupChild::Picture(picture) => {
                    media.insert(picture.media);
                }
                GroupChild::Group(group) => children(&group.children, text_boxes, media),
                GroupChild::Shape(_) => {}
            }
        }
    }
    match segment {
        Segment::TextBox(_) => *text_boxes += 1,
        Segment::Drawing { media: id, .. } | Segment::AnchoredDrawing { media: id, .. } => {
            media.insert(*id);
        }
        Segment::Group(group) => children(&group.children, text_boxes, media),
        _ => {}
    }
}

fn vml_is_floating(position: &VmlPosition) -> bool {
    position.left.is_some()
        || position.top.is_some()
        || position.h_align.is_some()
        || position.v_align.is_some()
        || position.z_index.is_some()
}

fn vml_textbox_is_positioned(position: &VmlPosition) -> bool {
    let has_axis_position = position.left.is_some()
        || position.top.is_some()
        || position.h_align.is_some()
        || position.v_align.is_some();
    let has_extent = position.width.is_some_and(|value| value > 0)
        && position.height.is_some_and(|value| value > 0);
    has_axis_position && has_extent
}

fn vml_body_can_float(wrap: &VmlWrap, position: &VmlPosition) -> bool {
    wrap.mode == Some(VmlWrapMode::TopAndBottom)
        && matches!(
            position.v_relative,
            Some(VmlRelFrame::Text | VmlRelFrame::Paragraph | VmlRelFrame::Line)
        )
}

fn vml_anchor(drawing: &VmlDrawing) -> (DrawingAnchor, Option<u32>) {
    vml_anchor_at(
        drawing,
        drawing.position.left.unwrap_or(0),
        drawing.position.top.unwrap_or(0),
    )
}

fn vml_anchor_at(
    drawing: &VmlDrawing,
    left_twips: i64,
    top_twips: i64,
) -> (DrawingAnchor, Option<u32>) {
    vml_anchor_from(&drawing.position, &drawing.wrap, left_twips, top_twips)
}

fn vml_anchor_from(
    position: &VmlPosition,
    wrap: &VmlWrap,
    left_twips: i64,
    top_twips: i64,
) -> (DrawingAnchor, Option<u32>) {
    let anchor = DrawingAnchor {
        horizontal: AnchorHorizontal {
            relative_from: vml_h_anchor(position.h_relative),
            position: position
                .h_align
                .map(vml_h_align)
                .map(HorizontalPosition::Align)
                .unwrap_or_else(|| HorizontalPosition::Offset(twip_emu_offset(left_twips))),
        },
        vertical: AnchorVertical {
            relative_from: vml_v_anchor(position.v_relative),
            position: position
                .v_align
                .map(vml_v_align)
                .map(VerticalPosition::Align)
                .unwrap_or_else(|| VerticalPosition::Offset(twip_emu_offset(top_twips))),
        },
        wrap: vml_wrap_mode(wrap.mode),
        wrap_text: wrap.side.map(|side| match side {
            VmlWrapSide::Both => WrapSide::BothSides,
            VmlWrapSide::Left => WrapSide::Left,
            VmlWrapSide::Right => WrapSide::Right,
            VmlWrapSide::Largest => WrapSide::Largest,
        }),
        wrap_distances: vml_wrap_distances(*wrap),
        wrap_polygon: None,
        behind_doc: position.behind_doc(),
        allow_overlap: true,
    };
    (anchor, position.z_index.map(vml_rel_height))
}

fn vml_rel_height(z_index: i32) -> u32 {
    (i64::from(z_index) - i64::from(i32::MIN)) as u32
}

fn vml_h_anchor(frame: Option<VmlRelFrame>) -> HorizontalAnchor {
    match frame {
        Some(VmlRelFrame::Page) => HorizontalAnchor::Page,
        Some(VmlRelFrame::Margin) => HorizontalAnchor::Margin,
        Some(VmlRelFrame::Text | VmlRelFrame::Column) => HorizontalAnchor::Column,
        Some(VmlRelFrame::Char) => HorizontalAnchor::Character,
        Some(VmlRelFrame::LeftMargin) => HorizontalAnchor::LeftMargin,
        Some(VmlRelFrame::RightMargin) => HorizontalAnchor::RightMargin,
        Some(VmlRelFrame::InsideMargin) => HorizontalAnchor::InsideMargin,
        Some(VmlRelFrame::OutsideMargin) => HorizontalAnchor::OutsideMargin,
        _ => HorizontalAnchor::Margin,
    }
}

fn vml_v_anchor(frame: Option<VmlRelFrame>) -> VerticalAnchor {
    match frame {
        Some(VmlRelFrame::Page) => VerticalAnchor::Page,
        Some(VmlRelFrame::Margin) | Some(VmlRelFrame::Column) => VerticalAnchor::Margin,
        Some(VmlRelFrame::Text | VmlRelFrame::Paragraph) => VerticalAnchor::Paragraph,
        Some(VmlRelFrame::Line) => VerticalAnchor::Line,
        Some(VmlRelFrame::TopMargin) => VerticalAnchor::TopMargin,
        Some(VmlRelFrame::BottomMargin) => VerticalAnchor::BottomMargin,
        Some(VmlRelFrame::InsideMargin) => VerticalAnchor::InsideMargin,
        Some(VmlRelFrame::OutsideMargin) => VerticalAnchor::OutsideMargin,
        _ => VerticalAnchor::Paragraph,
    }
}

fn vml_h_align(align: VmlHorizontalAlign) -> HorizontalAlign {
    match align {
        VmlHorizontalAlign::Left => HorizontalAlign::Left,
        VmlHorizontalAlign::Center => HorizontalAlign::Center,
        VmlHorizontalAlign::Right => HorizontalAlign::Right,
        VmlHorizontalAlign::Inside => HorizontalAlign::Inside,
        VmlHorizontalAlign::Outside => HorizontalAlign::Outside,
    }
}

fn vml_v_align(align: VmlVerticalAlign) -> VerticalAlign {
    match align {
        VmlVerticalAlign::Top => VerticalAlign::Top,
        VmlVerticalAlign::Center => VerticalAlign::Center,
        VmlVerticalAlign::Bottom => VerticalAlign::Bottom,
        VmlVerticalAlign::Inside => VerticalAlign::Inside,
        VmlVerticalAlign::Outside => VerticalAlign::Outside,
    }
}

fn vml_wrap_mode(mode: Option<VmlWrapMode>) -> WrapMode {
    match mode {
        Some(VmlWrapMode::Square) => WrapMode::Square,
        Some(VmlWrapMode::Tight) => WrapMode::Tight,
        Some(VmlWrapMode::Through) => WrapMode::Through,
        Some(VmlWrapMode::TopAndBottom) => WrapMode::TopAndBottom,
        Some(VmlWrapMode::None) | None => WrapMode::None,
    }
}

fn vml_wrap_distances(wrap: VmlWrap) -> WrapDistances {
    let distance = |index: usize| twip_emu_len(wrap.distances_twips[index].unwrap_or(0).max(0));
    WrapDistances {
        top_emu: distance(0),
        bottom_emu: distance(1),
        start_emu: distance(2),
        end_emu: distance(3),
    }
}

const HR_DEFAULT_THICKNESS_TWIPS: i64 = 30;

const HR_DEFAULT_COLOR: Rgba = Rgba {
    r: 0xA0,
    g: 0xA0,
    b: 0xA0,
    a: 255,
};

fn vml_hr_segment(drawing: &VmlDrawing, hr: VmlHr) -> Segment {
    let thickness_twips = drawing
        .position
        .height
        .filter(|h| *h > 0)
        .unwrap_or(HR_DEFAULT_THICKNESS_TWIPS);
    let color = vml_fill(&drawing.fill)
        .map(|fill| fill.flat_color())
        .unwrap_or(HR_DEFAULT_COLOR);
    let align = match hr.align {
        VmlHrAlign::Left => HorizontalRuleAlign::Left,
        VmlHrAlign::Center => HorizontalRuleAlign::Center,
        VmlHrAlign::Right => HorizontalRuleAlign::Right,
    };
    let width_permille = hr
        .pct_permille
        .unwrap_or(HR_FULL_WIDTH_PERMILLE)
        .clamp(1, HR_FULL_WIDTH_PERMILLE);
    Segment::HorizontalRule {
        align,
        width_permille,
        thickness_emu: twip_emu_len(thickness_twips),
        color,
    }
}

fn vml_fill(fill: &VmlFill) -> Option<Fill> {
    if !fill.on {
        return None;
    }
    if let Some(gradient) = &fill.gradient {
        let stops = gradient
            .stops
            .iter()
            .map(|stop| GradientStop {
                position: stop.position,
                color: vml_rgba(stop.color),
            })
            .collect();
        let kind = match gradient.kind {
            VmlGradientKind::Linear { angle } => GradientKind::Linear { angle },
            VmlGradientKind::Radial => GradientKind::Radial,
        };
        return Some(Fill::Gradient { stops, kind });
    }
    fill.color.map(|color| Fill::Solid(vml_rgba(color)))
}

fn vml_stroke(stroke: &VmlStroke) -> Option<ShapeStroke> {
    if !stroke.on {
        return None;
    }
    Some(ShapeStroke {
        color: stroke.color.map(vml_rgba).unwrap_or(Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        }),
        width_emu: twip_emu_len(stroke.weight_twips.unwrap_or(0)),
        dash: None,
        head_end: None,
        tail_end: None,
    })
}

fn vml_path_outline(fill: &VmlFill, stroke: &VmlStroke) -> ShapeStroke {
    let color = fill.color.or(stroke.color).map(vml_rgba).unwrap_or(Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    });
    ShapeStroke {
        color,
        width_emu: stroke.weight_twips.map(twip_emu_len).unwrap_or(0),
        dash: None,
        head_end: None,
        tail_end: None,
    }
}

fn vml_rgba(color: VmlColor) -> Rgba {
    Rgba {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    }
}

fn field_update_state(element: &BytesStart<'_>) -> FieldUpdateState {
    let flag = |name: &[u8]| {
        attribute_value(element, name).is_some_and(|value| is_true(Some(value.as_str())))
    };
    FieldUpdateState {
        locked: flag(b"fldLock"),
        dirty: flag(b"dirty"),
    }
}

#[cfg(test)]
mod vml_fill_tests {
    use super::*;
    use crate::docs::import::vml::parse_vml_pict;

    #[test]
    fn vml_two_color_gradient_maps_to_model_fill_gradient() {
        let xml = r##"<w:pict><v:rect style="position:absolute;margin-left:0pt;margin-top:0pt;width:100pt;height:20pt" fillcolor="#ff0000"><v:fill type="gradient" color2="#0000ff" angle="90"/></v:rect></w:pict>"##;
        let drawing = &parse_vml_pict(xml)[0];
        let Some(Fill::Gradient { stops, kind }) = vml_fill(&drawing.fill) else {
            panic!("VML gradient fill must map to Fill::Gradient, not Fill::Solid");
        };
        assert_eq!(
            stops,
            vec![
                GradientStop {
                    position: 0,
                    color: Rgba {
                        r: 0xff,
                        g: 0,
                        b: 0,
                        a: 255
                    },
                },
                GradientStop {
                    position: 100_000,
                    color: Rgba {
                        r: 0,
                        g: 0,
                        b: 0xff,
                        a: 255
                    },
                },
            ]
        );
        assert_eq!(
            kind,
            GradientKind::Linear {
                angle: 270 * 60_000
            }
        );
    }

    #[test]
    fn vml_radial_gradient_maps_to_radial_fill() {
        let xml = r##"<w:pict><v:oval style="position:absolute;margin-left:0pt;margin-top:0pt;width:60pt;height:60pt" fillcolor="red"><v:fill type="gradientRadial" color2="blue"/></v:oval></w:pict>"##;
        let drawing = &parse_vml_pict(xml)[0];
        let Some(Fill::Gradient { stops, kind }) = vml_fill(&drawing.fill) else {
            panic!("radial VML gradient must map to Fill::Gradient");
        };
        assert_eq!(kind, GradientKind::Radial);
        assert_eq!(stops.len(), 2);
    }

    #[test]
    fn vml_solid_fill_still_maps_to_solid() {
        let xml = r##"<w:pict><v:rect style="position:absolute;margin-left:0pt;margin-top:0pt;width:10pt;height:10pt" fillcolor="#123456"/></w:pict>"##;
        let drawing = &parse_vml_pict(xml)[0];
        assert_eq!(
            vml_fill(&drawing.fill),
            Some(Fill::Solid(Rgba {
                r: 0x12,
                g: 0x34,
                b: 0x56,
                a: 255
            }))
        );
    }
}
