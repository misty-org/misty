use serde::{Deserialize, Serialize};

use super::FieldUpdateState;
use super::LegacyVml;
use super::NumberingResolver;
use super::ObjectName;
use super::PropChange;
use super::{
    AbstractNumberingId, BlockNode, BookmarkId, BorderEdge, ColorScheme, CommentId, DefinitionMap,
    FontDescriptor, FontScheme, FormatScheme, HeaderFooterId, MediaId, NoteId, NumberingInstanceId,
    ParagraphProperties, RunProperties, SectionId, ShapeStyleRef, StyleId, StyleKind,
    TableCellProperties, TableProperties, TableRowProperties, TextDirection,
};
use super::{Chart, ChartId};
use super::{FieldKind, FieldRangeId};
use super::{FontName, Rgba};

use super::EmbeddedFontProgram;
use crate::docs::model::NodeId;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TableStyleRegion {
    WholeTable,
    FirstRow,
    LastRow,
    FirstColumn,
    LastColumn,
    Band1Horizontal,
    Band2Horizontal,
    Band1Vertical,
    Band2Vertical,
    NorthEastCell,
    NorthWestCell,
    SouthEastCell,
    SouthWestCell,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableStyleOverride {
    pub region: TableStyleRegion,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paragraph: Option<ParagraphProperties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<RunProperties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<TableProperties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_row: Option<TableRowProperties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_cell: Option<TableCellProperties>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Style {
    pub kind: StyleKind,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub is_default: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub custom_style: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aliases: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub based_on: Option<StyleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<StyleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<StyleId>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_priority: Option<i32>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub semi_hidden: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub unhide_when_used: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub q_format: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub locked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph: Option<ParagraphProperties>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<RunProperties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<TableProperties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_row: Option<TableRowProperties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_cell: Option<TableCellProperties>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditional: Vec<TableStyleOverride>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentDefaults {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph: Option<ParagraphProperties>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<RunProperties>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NumberFormat {
    Decimal,
    Bullet,
    LowerRoman,
    UpperRoman,
    LowerLetter,
    UpperLetter,
    Ordinal,
    CardinalText,
    OrdinalText,
    DecimalZero,
    None,
    Other(String),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LevelJustification {
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LevelSuffix {
    Tab,
    Space,
    Nothing,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PictureBullet {
    pub media: MediaId,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NumberingLevel {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_bullet: Option<PictureBullet>,
    pub level: u8,
    pub start: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_fmt: Option<NumberFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lvl_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lvl_jc: Option<LevelJustification>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suff: Option<LevelSuffix>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub is_lgl: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paragraph_properties: Option<ParagraphProperties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_properties: Option<RunProperties>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_ref: Option<StyleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lvl_restart: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pstyle: Option<StyleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_code: Option<String>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub tentative: bool,
}

impl NumberingLevel {
    #[must_use]
    pub fn is_valid_template_code(code: &str) -> bool {
        (1..=8).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_hexdigit())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AbstractNumbering {
    pub levels: Vec<NumberingLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multi_level_type: Option<MultiLevelType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_style_link: Option<StyleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_link: Option<StyleId>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MultiLevelType {
    SingleLevel,
    Multilevel,
    HybridMultilevel,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NumberingOverride {
    pub level: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<NumberingLevel>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NumberingInstance {
    pub abstract_ref: AbstractNumberingId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<NumberingOverride>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageSize {
    pub width_twips: i32,
    pub height_twips: i32,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageMargins {
    pub top_twips: i32,
    pub bottom_twips: i32,
    pub start_twips: i32,
    pub end_twips: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_twips: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer_twips: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gutter_twips: Option<i32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ColumnDef {
    pub width_twips: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_twips: Option<i32>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SectionColumns {
    pub count: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_twips: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equal_width: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<ColumnDef>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SectionType {
    NextPage,
    Continuous,
    EvenPage,
    OddPage,
    NextColumn,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PageVerticalAlignment {
    Top,
    Center,
    Both,
    Bottom,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageNumbering {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<NumberFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<i32>,
}

impl PageNumbering {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DocGridType {
    Default,
    Lines,
    LinesAndChars,
    SnapToChars,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocGrid {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_type: Option<DocGridType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_pitch: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char_space: Option<i32>,
}

impl DocGrid {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderFooterKind {
    Default,
    First,
    Even,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeaderFooterRef {
    pub kind: HeaderFooterKind,
    pub reference: HeaderFooterId,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PageOrientation {
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PageBorderDisplay {
    AllPages,
    FirstPage,
    NotFirstPage,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PageBorderOffset {
    Page,
    Text,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageBorders {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<PageBorderDisplay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_from: Option<PageBorderOffset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<BorderEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<BorderEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<BorderEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<BorderEdge>,
}

impl PageBorders {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineNumberRestart {
    NewPage,
    NewSection,
    Continuous,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineNumbering {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count_by: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart: Option<LineNumberRestart>,
}

impl LineNumbering {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

pub const MAX_WATERMARK_TEXT_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WatermarkLayout {
    #[default]
    Diagonal,
    Horizontal,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatermarkText {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<FontName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_half_points: Option<u32>,
    pub color: Rgba,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape_box: Option<WatermarkBox>,
}

pub const MAX_WATERMARK_BOX_TWIPS: u32 = 63_360;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatermarkBox {
    pub width_twips: u32,
    pub height_twips: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatermarkPicture {
    pub media: MediaId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_percent: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub washout: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WatermarkContent {
    Text(WatermarkText),
    Picture(WatermarkPicture),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Watermark {
    pub content: WatermarkContent,
    #[serde(default)]
    pub layout: WatermarkLayout,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub semi_transparent: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NotePosition {
    PageBottom,
    BeneathText,
    SectionEnd,
    DocumentEnd,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoteNumberRestart {
    Continuous,
    EachSection,
    EachPage,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteProperties {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<NotePosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_format: Option<NumberFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_start: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_restart: Option<NoteNumberRestart>,
}

impl NoteProperties {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PaperSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<i32>,
}

impl PaperSource {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SectionBoundary {
    pub id: SectionId,
    pub page_size: PageSize,
    pub page_margins: PageMargins,
    pub columns: SectionColumns,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<HeaderFooterRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub footers: Vec<HeaderFooterRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_type: Option<SectionType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_page: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical_alignment: Option<PageVerticalAlignment>,
    #[serde(default, skip_serializing_if = "PageNumbering::is_empty")]
    pub page_numbering: PageNumbering,
    #[serde(default, skip_serializing_if = "DocGrid::is_empty")]
    pub doc_grid: DocGrid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<PageOrientation>,
    #[serde(default, skip_serializing_if = "PaperSource::is_empty")]
    pub paper_source: PaperSource,
    #[serde(default, skip_serializing_if = "PageBorders::is_empty")]
    pub page_borders: PageBorders,
    #[serde(default, skip_serializing_if = "LineNumbering::is_empty")]
    pub line_numbering: LineNumbering,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<Watermark>,
    #[serde(default, skip_serializing_if = "NoteProperties::is_empty")]
    pub footnote_props: NoteProperties,
    #[serde(default, skip_serializing_if = "NoteProperties::is_empty")]
    pub endnote_props: NoteProperties,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_direction: Option<TextDirection>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub bidi: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_change: Option<PropChange<SectionBoundary>>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeaderFooter {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<BlockNode>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Note {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<BlockNode>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Comment {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<BlockNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initials: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub para_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_para_id: Option<String>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub durable_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Person {
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence: Option<PresenceInfo>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PresenceInfo {
    pub provider_id: String,
    pub user_id: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Bookmark {
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldRange {
    pub instruction: String,
    #[serde(default)]
    pub kind: FieldKind,
    #[serde(default, skip_serializing_if = "FieldUpdateState::is_empty")]
    pub update: FieldUpdateState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MediaReference {
    pub relationship_id: String,
    pub media_type: String,
    pub part_name: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProofState {
    Clean,
    Dirty,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProofStateSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spelling: Option<ProofState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grammar: Option<ProofState>,
}

impl ProofStateSettings {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DocumentProtectionEdit {
    None,
    ReadOnly,
    Comments,
    TrackedChanges,
    Forms,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentProtection {
    pub edit: DocumentProtectionEdit,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub enforcement: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub formatting: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<PasswordVerifier>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PasswordAttribute {
    AlgorithmName,
    HashValue,
    SaltValue,
    SpinCount,
    CryptProviderType,
    CryptAlgorithmClass,
    CryptAlgorithmType,
    CryptAlgorithmSid,
    CryptSpinCount,
    CryptProvider,
    AlgIdExt,
    AlgIdExtSource,
    CryptProviderTypeExt,
    CryptProviderTypeExtSource,
    Hash,
    Salt,
}

impl PasswordAttribute {
    pub const ALL: [Self; 16] = [
        Self::AlgorithmName,
        Self::HashValue,
        Self::SaltValue,
        Self::SpinCount,
        Self::CryptProviderType,
        Self::CryptAlgorithmClass,
        Self::CryptAlgorithmType,
        Self::CryptAlgorithmSid,
        Self::CryptSpinCount,
        Self::CryptProvider,
        Self::AlgIdExt,
        Self::AlgIdExtSource,
        Self::CryptProviderTypeExt,
        Self::CryptProviderTypeExtSource,
        Self::Hash,
        Self::Salt,
    ];

    #[must_use]
    pub const fn local_name(self) -> &'static str {
        match self {
            Self::AlgorithmName => "algorithmName",
            Self::HashValue => "hashValue",
            Self::SaltValue => "saltValue",
            Self::SpinCount => "spinCount",
            Self::CryptProviderType => "cryptProviderType",
            Self::CryptAlgorithmClass => "cryptAlgorithmClass",
            Self::CryptAlgorithmType => "cryptAlgorithmType",
            Self::CryptAlgorithmSid => "cryptAlgorithmSid",
            Self::CryptSpinCount => "cryptSpinCount",
            Self::CryptProvider => "cryptProvider",
            Self::AlgIdExt => "algIdExt",
            Self::AlgIdExtSource => "algIdExtSource",
            Self::CryptProviderTypeExt => "cryptProviderTypeExt",
            Self::CryptProviderTypeExtSource => "cryptProviderTypeExtSource",
            Self::Hash => "hash",
            Self::Salt => "salt",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PasswordVerifier {
    pub attributes: Vec<(PasswordAttribute, String)>,
}

impl PasswordVerifier {
    pub const MAX_VALUE_LEN: usize = 1024;

    #[must_use]
    pub fn is_storable(value: &str) -> bool {
        !value.is_empty() && value.len() <= Self::MAX_VALUE_LEN
    }

    pub fn set(&mut self, attribute: PasswordAttribute, value: String) -> bool {
        if !Self::is_storable(&value) {
            return false;
        }
        match self
            .attributes
            .binary_search_by(|(name, _)| name.cmp(&attribute))
        {
            Ok(index) => self.attributes[index].1 = value,
            Err(index) => self.attributes.insert(index, (attribute, value)),
        }
        true
    }

    #[must_use]
    pub fn get(&self, attribute: PasswordAttribute) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(name, _)| *name == attribute)
            .map(|(_, value)| value.as_str())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.attributes.is_empty()
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WriteProtection {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub recommended: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<PasswordVerifier>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ZoomMode {
    None,
    FullPage,
    BestFit,
    TextFit,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Zoom {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ZoomMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u16>,
}

impl Zoom {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DocumentView {
    None,
    Print,
    Outline,
    MasterPages,
    Normal,
    Web,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeFontLanguages {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub east_asia: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bidi: Option<String>,
}

impl ThemeFontLanguages {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.latin.is_none() && self.east_asia.is_none() && self.bidi.is_none()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompatSetting {
    pub name: String,
    pub uri: String,
    pub val: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentSettings {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub embed_true_type_fonts: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub embed_system_fonts: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub save_subset_fonts: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub even_and_odd_headers: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub mirror_margins: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub track_changes: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub update_fields: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_tab_stop: Option<i32>,
    #[serde(default, skip_serializing_if = "ProofStateSettings::is_empty")]
    pub proof_state: ProofStateSettings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_protection: Option<DocumentProtection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_protection: Option<WriteProtection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_table_style: Option<String>,
    #[serde(default, skip_serializing_if = "Zoom::is_empty")]
    pub zoom: Zoom,
    #[serde(default, skip_serializing_if = "NoteProperties::is_empty")]
    pub footnote_props: NoteProperties,
    #[serde(default, skip_serializing_if = "NoteProperties::is_empty")]
    pub endnote_props: NoteProperties,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compat: Vec<CompatSetting>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub adjust_line_height_in_table: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub auto_hyphenation: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyphenation_zone: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consecutive_hyphen_limit: Option<i32>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub do_not_hyphenate_caps: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub display_background_shape: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<DocumentView>,
    #[serde(default, skip_serializing_if = "ThemeFontLanguages::is_empty")]
    pub theme_font_languages: ThemeFontLanguages,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub save_preview_picture: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub use_fe_layout: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub do_not_auto_compress_pictures: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimal_symbol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_separator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id_w14: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id_w15: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_image_dpi: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub math_properties_xml: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape_defaults_xml: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_shape_defaults_xml: Option<String>,
    #[serde(default, skip_serializing_if = "DrawingGrid::is_empty")]
    pub drawing_grid: DrawingGrid,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compat_options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached_template: Option<String>,
}

pub const MAX_ATTACHED_TEMPLATE_BYTES: usize = 2048;

pub const LEGACY_COMPAT_OPTIONS: [&str; 65] = [
    "useSingleBorderforContiguousCells",
    "wpJustification",
    "noTabHangInd",
    "noLeading",
    "spaceForUL",
    "noColumnBalance",
    "balanceSingleByteDoubleByteWidth",
    "noExtraLineSpacing",
    "doNotLeaveBackslashAlone",
    "ulTrailSpace",
    "doNotExpandShiftReturn",
    "spacingInWholePoints",
    "lineWrapLikeWord6",
    "printBodyTextBeforeHeader",
    "printColBlack",
    "wpSpaceWidth",
    "showBreaksInFrames",
    "subFontBySize",
    "suppressBottomSpacing",
    "suppressTopSpacing",
    "suppressSpacingAtTopOfPage",
    "suppressTopSpacingWP",
    "suppressSpBfAfterPgBrk",
    "swapBordersFacingPages",
    "convMailMergeEsc",
    "truncateFontHeightsLikeWP6",
    "mwSmallCaps",
    "usePrinterMetrics",
    "doNotSuppressParagraphBorders",
    "wrapTrailSpaces",
    "footnoteLayoutLikeWW8",
    "shapeLayoutLikeWW8",
    "alignTablesRowByRow",
    "forgetLastTabAlignment",
    "adjustLineHeightInTable",
    "autoSpaceLikeWord95",
    "noSpaceRaiseLower",
    "doNotUseHTMLParagraphAutoSpacing",
    "layoutRawTableWidth",
    "layoutTableRowsApart",
    "useWord97LineBreakRules",
    "doNotBreakWrappedTables",
    "doNotSnapToGridInCell",
    "selectFldWithFirstOrLastChar",
    "applyBreakingRules",
    "doNotWrapTextWithPunct",
    "doNotUseEastAsianBreakRules",
    "useWord2002TableStyleRules",
    "growAutofit",
    "useFELayout",
    "useNormalStyleForList",
    "doNotUseIndentAsNumberingTabStop",
    "useAltKinsokuLineBreakRules",
    "allowSpaceOfSameStyleInTable",
    "doNotSuppressIndentation",
    "doNotAutofitConstrainedTables",
    "autofitToFirstFixedWidthCell",
    "underlineTabInNumList",
    "displayHangulFixedWidth",
    "splitPgBreakAndParaMark",
    "doNotVertAlignCellWithSp",
    "doNotBreakConstrainedForcedTable",
    "doNotVertAlignInTxbx",
    "useAnsiKerningPairs",
    "cachedColBalance",
];

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DrawingGrid {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub horizontal_spacing: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical_spacing: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_horizontal_every: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_vertical_every: Option<u32>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub do_not_use_margins_for_origin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub horizontal_origin: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical_origin: Option<u32>,
}

impl DrawingGrid {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

pub const MAX_SETTINGS_TOKEN_BYTES: usize = 255;

pub const MAX_SETTINGS_FRAGMENT_BYTES: usize = 64 * 1024;

impl DocumentSettings {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    #[must_use]
    pub fn is_valid_token(token: &str) -> bool {
        !token.is_empty() && token.len() <= MAX_SETTINGS_TOKEN_BYTES
    }

    #[must_use]
    pub fn is_valid_document_id_w14(id: &str) -> bool {
        (1..=8).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_hexdigit())
    }

    #[must_use]
    pub fn is_valid_document_id_w15(id: &str) -> bool {
        let Some(inner) = id.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) else {
            return false;
        };
        let groups: Vec<&str> = inner.split('-').collect();
        groups.len() == 5
            && groups.iter().zip([8, 4, 4, 4, 12]).all(|(group, length)| {
                group.len() == length && group.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
    }

    #[must_use]
    pub const fn is_valid_image_dpi(dpi: u32) -> bool {
        dpi >= 1 && dpi <= 32_767
    }

    #[must_use]
    pub fn is_compat_option(name: &str) -> bool {
        name != "adjustLineHeightInTable"
            && name != "useFELayout"
            && LEGACY_COMPAT_OPTIONS.contains(&name)
    }
}

pub const MAX_LATENT_STYLE_EXCEPTIONS: usize = 4096;

pub const MAX_LATENT_STYLE_NAME_BYTES: usize = 255;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LatentStyles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_locked_state: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_ui_priority: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_semi_hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_unhide_when_used: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_q_format: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exceptions: Vec<LsdException>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LsdException {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_priority: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semi_hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unhide_when_used: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q_format: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Definitions {
    #[serde(default)]
    pub styles: DefinitionMap<StyleId, Style>,
    #[serde(default)]
    pub abstract_numbering: DefinitionMap<AbstractNumberingId, AbstractNumbering>,
    #[serde(default)]
    pub numbering: DefinitionMap<NumberingInstanceId, NumberingInstance>,
    #[serde(default)]
    pub sections: Vec<SectionBoundary>,
    #[serde(default)]
    pub media: DefinitionMap<MediaId, MediaReference>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub footnotes: DefinitionMap<NoteId, Note>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub endnotes: DefinitionMap<NoteId, Note>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub headers: DefinitionMap<HeaderFooterId, HeaderFooter>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub footers: DefinitionMap<HeaderFooterId, HeaderFooter>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub comments: DefinitionMap<CommentId, Comment>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub bookmarks: DefinitionMap<BookmarkId, Bookmark>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub field_ranges: DefinitionMap<FieldRangeId, FieldRange>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub charts: DefinitionMap<ChartId, Chart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_defaults: Option<DocumentDefaults>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latent_styles: Option<LatentStyles>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub font_table: Vec<FontDescriptor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub font_programs: Vec<EmbeddedFontProgram>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_scheme: Option<FontScheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_scheme: Option<ColorScheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_scheme_xml: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_scheme: Option<FormatScheme>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub shape_styles: DefinitionMap<NodeId, ShapeStyleRef>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub object_names: DefinitionMap<NodeId, ObjectName>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub form_protection: DefinitionMap<SectionId, bool>,
    #[serde(default, skip_serializing_if = "DefinitionMap::is_empty")]
    pub legacy_vml: DefinitionMap<NodeId, LegacyVml>,
    #[serde(default, skip_serializing_if = "DocumentSettings::is_default")]
    pub settings: DocumentSettings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<Person>,
}

impl Definitions {
    #[must_use]
    pub fn numbering_resolver(&self) -> NumberingResolver<'_> {
        NumberingResolver::new(&self.styles, &self.numbering, &self.abstract_numbering)
    }

    #[must_use]
    pub fn locks_aspect_ratio(&self, id: NodeId) -> bool {
        self.object_names
            .get(&id)
            .is_some_and(|entry| entry.locks.locks_aspect_ratio())
    }

    #[must_use]
    pub fn section_form_protection(&self, section: SectionId) -> Option<bool> {
        self.form_protection.get(&section).copied()
    }

    #[must_use]
    pub fn style_locked(&self, style: StyleId) -> bool {
        match self.styles.get(&style) {
            Some(defined) => defined.locked,
            None => self
                .latent_styles
                .as_ref()
                .and_then(|latent| latent.default_locked_state)
                .unwrap_or(false),
        }
    }
}
