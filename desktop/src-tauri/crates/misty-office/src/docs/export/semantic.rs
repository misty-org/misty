use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Write};

use crate::docs::import::{RelationshipOwner, RetainedParts};
use crate::docs::model::NodeId;
use crate::docs::model::strip_xml_forbidden;
use crate::docs::model::v1::BookmarkId;
use crate::docs::model::v1::DocumentView;
use crate::docs::model::v1::DrawingHyperlink;
use crate::docs::model::v1::FieldUpdateState;
use crate::docs::model::v1::LEGACY_COMPAT_OPTIONS;
use crate::docs::model::v1::ObjectName;
use crate::docs::model::v1::PageSize;
use crate::docs::model::v1::PasswordVerifier;
use crate::docs::model::v1::SectionId;
use crate::docs::model::v1::ShapeShadow;
use crate::docs::model::v1::Watermark;
use crate::docs::model::v1::WatermarkContent;
use crate::docs::model::v1::WatermarkLayout;
use crate::docs::model::v1::WatermarkText;
use crate::docs::model::v1::WrapSide;
use crate::docs::model::v1::{
    AbstractNumbering, AbstractNumberingId, Alignment, AltChunk, AnchorHorizontal, AnchorVertical,
    AnchoredDrawing, AppProperties, BlockNode, BorderEdge, BreakKind, CellMergeAnnotation,
    CellMergeRevision, CellVerticalAlignment, CnfStyle, Color, ColorScheme, Comment, CommentId,
    CoreProperties, CropRect, CustomProperty, CustomValue, DashStyle, DefinitionMap, Definitions,
    DocGridType, Document, DocumentDefaults, DocumentProtectionEdit, DocumentSettings,
    DropCapFrame, DropCapMode, EmbeddedKind, EmbeddedObject, EmbeddedPart, EmphasisMark, Extent,
    Fill, FontCollection, FontDescriptor, FontFamilyKind, FontPitch, FontRef, FontScheme,
    FormCheckBoxSize, FormFieldData, FormFieldKind, FormTextType, FrameHorizontalAlignment,
    FrameHorizontalAnchor, FrameVerticalAlignment, FrameVerticalAnchor, FrameWrap, GradientKind,
    GradientStop, GridColumn, GroupChild, GroupShape, GroupTextBox, GroupTransform, HeaderFooterId,
    HeaderFooterKind, HeightRule, HighlightColor, HorizontalAlign, HorizontalAnchor,
    HorizontalPosition, HorizontalRuleAlign, HyperlinkTarget, InlineNode, LatentStyles,
    LevelJustification, LevelSuffix, LineEnd, LineEndKind, LineEndSize, LineNumberRestart,
    LineRule, MarkRevision, MarkRevisionKind, MediaId, MediaReference, MoveKind, Note, NoteId,
    NoteKind, NoteNumberRestart, NotePosition, NoteProperties, NumberFormat, NumberingInstance,
    NumberingInstanceId, NumberingLevel, OPACITY_FULL, PageBorderDisplay, PageBorderOffset,
    PageOrientation, PageVerticalAlignment, ParagraphProperties, Person, PointEmu,
    PositionalTabAlignment, PositionalTabLeader, PositionalTabRelativeTo, ProofState, PropChange,
    RevisionKind, RgbColor, Rgba, RunFontHint, RunProperties, SchemeColor, SdtCheckbox,
    SdtCheckboxSymbol, SdtControlData, SdtControlKind, SdtDate, SdtListItem, SdtLock,
    SdtProperties, SectionBoundary, SectionType, ShapeAdjustment, ShapeGeometry, ShapeStroke,
    Style, StyleId, StyleKind, TabAlignment, TabLeader, Table, TableAnchor, TableBorders,
    TableCell, TableCellProperties, TableFloatPosition, TableLayout, TableOverlap, TableProperties,
    TableRow, TableRowProperties, TableStyleOverride, TableStyleRegion, TableWidth, TableXAlign,
    TableYAlign, TextBox, TextBoxAutoFit, TextBoxBodyProperties, TextBoxHorizontalOverflow,
    TextBoxVerticalAnchor, TextBoxVerticalOverflow, TextDirection, ThemeColorRef, ThemeFontRef,
    VerticalAlign, VerticalAlignment, VerticalAnchor, VerticalMerge, VerticalPosition,
    VerticalTextAlignment, WidthType, WordprocessingGroup, WrapMode, Zoom, ZoomMode,
};
use crate::docs::model::v1::{LockElement, LockFlags, ObjectLocks};
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::docs::export::ExportError;
use crate::docs::export::chart::{GeneratedChartPart, generate_chart_parts};
use crate::docs::export::chart_workbook::WORKBOOK_CT;
use crate::docs::export::font_programs::ProgramEmbed;
use crate::docs::export::legacy_vml::LegacyVmlWrites;
use crate::docs::export::report::{Disposition, DocxExport, ModelOutcome, Reporter};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const DOC_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const DOC_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const TEMPLATE_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const HYPERLINK_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const FONT_TABLE_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable";
const FONT_TABLE_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml";
const THEME_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
const THEME_CT: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
const STYLES_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
const STYLES_CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml";
const NUMBERING_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";
const NUMBERING_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";
const FOOTNOTES_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes";
const FOOTNOTES_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml";
const ENDNOTES_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes";
const ENDNOTES_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml";
const COMMENTS_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
const COMMENTS_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
// Comment companion parts: threading, durable ids, and identity.
const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15_NS: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const W16CID_NS: &str = "http://schemas.microsoft.com/office/word/2016/wordml/cid";
const COMMENTS_EXTENDED_REL_TYPE: &str =
    "http://schemas.microsoft.com/office/2011/relationships/commentsExtended";
const COMMENTS_EXTENDED_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml";
const COMMENTS_IDS_REL_TYPE: &str =
    "http://schemas.microsoft.com/office/2016/relationships/commentsIds";
const COMMENTS_IDS_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.commentsIds+xml";
const PEOPLE_REL_TYPE: &str = "http://schemas.microsoft.com/office/2011/relationships/people";
const PEOPLE_CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.people+xml";
const HEADER_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const HEADER_CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
const FOOTER_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer";
const FOOTER_CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml";
const ATTACHED_TEMPLATE_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/attachedTemplate";
const ATTACHED_TEMPLATE_REL_ID: &str = "rId1";
const SETTINGS_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings";
const SETTINGS_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const WPS_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
const WPG_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";
const M_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const V_NS: &str = "urn:schemas-microsoft-com:vml";
const O_NS: &str = "urn:schemas-microsoft-com:office:office";
const C_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const DGM_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
const CHART_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const DIAGRAM_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
const IMAGE_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const FONT_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/font";
const OBFUSCATED_FONT_CT: &str = "application/vnd.openxmlformats-officedocument.obfuscatedFont";
const CORE_PROPS_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const CORE_PROPS_CT: &str = "application/vnd.openxmlformats-package.core-properties+xml";
const APP_PROPS_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
const APP_PROPS_CT: &str = "application/vnd.openxmlformats-officedocument.extended-properties+xml";
const CUSTOM_PROPS_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties";
const CUSTOM_PROPS_CT: &str = "application/vnd.openxmlformats-officedocument.custom-properties+xml";
const CP_NS: &str = "http://schemas.openxmlformats.org/package/2006/metadata/core-properties";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";
const DCTERMS_NS: &str = "http://purl.org/dc/terms/";
const DCMITYPE_NS: &str = "http://purl.org/dc/dcmitype/";
const XSI_NS: &str = "http://www.w3.org/2001/XMLSchema-instance";
const EXT_PROPS_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties";
const CUSTOM_PROPS_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/custom-properties";
const VT_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes";
const CUSTOM_PROPS_FMTID: &str = "{D5CDD505-2E9C-101B-9397-08002B2CF9AE}";

struct DocPropPart {
    part_name: &'static str,
    content_type: &'static str,
    rel_type: &'static str,
    target: &'static str,
    bytes: Vec<u8>,
}

fn media_extension(part_name: &str) -> String {
    part_name
        .rsplit('/')
        .next()
        .and_then(|file| file.rsplit_once('.'))
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .filter(|ext| !ext.is_empty())
        .unwrap_or_else(|| "bin".to_owned())
}

fn word_relative_target(part_name: &str) -> String {
    match part_name.strip_prefix("word/") {
        Some(inside) => inside.to_owned(),
        None => format!("../{part_name}"),
    }
}

pub(crate) fn is_writable_part_name(part_name: &str, binary: bool) -> bool {
    let lower = part_name.to_ascii_lowercase();
    !part_name.is_empty()
        && !part_name.starts_with('/')
        && !part_name.contains('\\')
        && part_name
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
        && lower != "[content_types].xml"
        && !lower.split('/').any(|segment| segment == "_rels")
        && !lower.ends_with(".rels")
        && !(binary && lower.ends_with(".xml"))
}

struct ExtraPart {
    part_name: String,
    content_type: &'static str,
    rel_type: &'static str,
    target: String,
    bytes: Vec<u8>,
    rel_id: Option<String>,
    own_rels: Vec<RelEntry>,
    own_media: Vec<MediaRel>,
    own_embedded: Vec<EmbeddedRelEntry>,
}

impl ExtraPart {
    fn new(
        part_name: &str,
        content_type: &'static str,
        rel_type: &'static str,
        target: &str,
        bytes: Vec<u8>,
    ) -> Self {
        Self {
            part_name: part_name.to_owned(),
            content_type,
            rel_type,
            target: target.to_owned(),
            bytes,
            rel_id: None,
            own_rels: Vec::new(),
            own_media: Vec::new(),
            own_embedded: Vec::new(),
        }
    }

    fn with_own_media(mut self, own_media: Vec<MediaRel>) -> Self {
        self.own_media = own_media;
        self
    }

    fn with_own_embedded(mut self, own_embedded: Vec<EmbeddedRelEntry>) -> Self {
        self.own_embedded = own_embedded;
        self
    }

    fn with_own_rels(mut self, own_rels: Vec<RelEntry>) -> Self {
        self.own_rels = own_rels;
        self
    }

    fn with_rel_id(mut self, rel_id: String) -> Self {
        self.rel_id = Some(rel_id);
        self
    }
}

type RelEntry = (String, String);

type MediaRel = (String, String);

type PartWithRels = (Vec<u8>, Vec<RelEntry>, Vec<MediaRel>);

struct SurfaceEmbedded<'a> {
    available: &'a BTreeSet<String>,
    own: &'a [EmbeddedRelEntry],
}

impl SurfaceEmbedded<'_> {
    fn reserved(&self, own_media: &[MediaRel]) -> BTreeSet<String> {
        own_media
            .iter()
            .map(|(id, _)| id.clone())
            .chain(self.own.iter().map(|(id, _, _, _)| id.clone()))
            .collect()
    }
}

struct RelBuilder {
    next: u32,
    by_url: BTreeMap<String, String>,
    entries: Vec<RelEntry>,
    reserved: BTreeSet<String>,
}

impl RelBuilder {
    fn new(reserved: BTreeSet<String>) -> Self {
        Self {
            next: 0,
            by_url: BTreeMap::new(),
            entries: Vec::new(),
            reserved,
        }
    }

    fn mint(&mut self) -> String {
        loop {
            self.next += 1;
            let id = format!("rId{}", self.next);
            if !self.reserved.contains(&id) {
                return id;
            }
        }
    }

    fn hyperlink(&mut self, url: &str) -> String {
        if let Some(id) = self.by_url.get(url) {
            return id.clone();
        }
        let id = self.mint();
        self.by_url.insert(url.to_string(), id.clone());
        self.entries.push((id.clone(), url.to_string()));
        id
    }
}

#[derive(Default)]
struct IdTokens {
    abstract_numbering: BTreeMap<AbstractNumberingId, u32>,
    numbering: BTreeMap<NumberingInstanceId, u32>,
    footnotes: BTreeMap<NoteId, u32>,
    endnotes: BTreeMap<NoteId, u32>,
    comments: BTreeMap<CommentId, u32>,
    bookmarks: BTreeMap<BookmarkId, u32>,
    watermark_headers: BTreeMap<SectionId, Vec<(HeaderFooterKind, String)>>,
    form_protection: BTreeMap<SectionId, bool>,
}

impl IdTokens {
    fn new(defs: &Definitions, available_media: &DefinitionMap<MediaId, MediaReference>) -> Self {
        fn number<K: Copy + Ord, V>(map: &DefinitionMap<K, V>) -> BTreeMap<K, u32> {
            map.iter()
                .enumerate()
                .map(|(index, (id, _))| (*id, u32::try_from(index + 1).unwrap_or(u32::MAX)))
                .collect()
        }
        let mut watermark_headers: BTreeMap<SectionId, Vec<(HeaderFooterKind, String)>> =
            BTreeMap::new();
        for synth in watermark_plan(defs, available_media).synthesized {
            watermark_headers
                .entry(synth.section)
                .or_default()
                .push((synth.kind, synth.rel_id));
        }
        Self {
            abstract_numbering: number(&defs.abstract_numbering),
            numbering: number(&defs.numbering),
            footnotes: number(&defs.footnotes),
            endnotes: number(&defs.endnotes),
            comments: number(&defs.comments),
            bookmarks: number(&defs.bookmarks),
            watermark_headers,
            form_protection: defs
                .form_protection
                .iter()
                .map(|(id, protected)| (*id, *protected))
                .collect(),
        }
    }

    fn form_protection(&self, section: SectionId) -> Option<bool> {
        self.form_protection.get(&section).copied()
    }

    fn watermark_headers(&self, section: SectionId) -> &[(HeaderFooterKind, String)] {
        self.watermark_headers
            .get(&section)
            .map_or(&[][..], Vec::as_slice)
    }

    fn note(&self, id: NoteId) -> String {
        self.footnotes
            .get(&id)
            .or_else(|| self.endnotes.get(&id))
            .copied()
            .unwrap_or(0)
            .to_string()
    }

    fn comment(&self, id: CommentId) -> String {
        self.comments.get(&id).copied().unwrap_or(0).to_string()
    }

    fn bookmark(&self, id: BookmarkId) -> String {
        self.bookmarks.get(&id).copied().unwrap_or(0).to_string()
    }

    fn abstract_numbering(&self, id: AbstractNumberingId) -> String {
        self.abstract_numbering
            .get(&id)
            .copied()
            .unwrap_or(0)
            .to_string()
    }

    fn numbering(&self, id: NumberingInstanceId) -> String {
        self.numbering.get(&id).copied().unwrap_or(0).to_string()
    }
}

struct Ctx<'a> {
    defs: &'a Definitions,
    media: &'a DefinitionMap<MediaId, MediaReference>,
    embedded_parts: Option<&'a BTreeSet<String>>,
    rels: RelBuilder,
    tokens: IdTokens,
    doc_pr_ids: &'a DocPrIds,
    legacy: &'a LegacyVmlWrites,
}

#[derive(Debug, Default)]
struct DocPrIds(std::cell::Cell<u32>);

impl DocPrIds {
    fn next(&self) -> u32 {
        let id = self.0.get().saturating_add(1);
        self.0.set(id);
        id
    }
}

pub fn write_document(
    document: &Document,
    media: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, ExportError> {
    export_document(document, media).map(|export| export.bytes)
}

pub fn export_document(
    document: &Document,
    media: &BTreeMap<String, Vec<u8>>,
) -> Result<DocxExport, ExportError> {
    export_document_with_retained_parts(document, media, &RetainedParts::default())
}

pub fn write_document_with_retained_parts(
    document: &Document,
    media: &BTreeMap<String, Vec<u8>>,
    retained_parts: &RetainedParts,
) -> Result<Vec<u8>, ExportError> {
    export_document_with_retained_parts(document, media, retained_parts).map(|export| export.bytes)
}

pub fn export_document_with_retained_parts(
    document: &Document,
    media: &BTreeMap<String, Vec<u8>>,
    retained_parts: &RetainedParts,
) -> Result<DocxExport, ExportError> {
    export_package(document, media, retained_parts, PackageKind::Document)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PackageKind {
    #[default]
    Document,
    Template,
}

pub fn export_package(
    document: &Document,
    media: &BTreeMap<String, Vec<u8>>,
    retained_parts: &RetainedParts,
    kind: PackageKind,
) -> Result<DocxExport, ExportError> {
    export_package_with_options(
        document,
        media,
        retained_parts,
        kind,
        ExportOptions::default(),
    )
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct ExportOptions {
    pub stale_statistics: Option<DocumentStatistics>,
}

impl ExportOptions {
    #[must_use]
    pub const fn statistics_stale_since(mut self, source: DocumentStatistics) -> Self {
        self.stale_statistics = Some(source);
        self
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DocumentStatistics {
    pub pages: Option<i64>,
    pub words: Option<i64>,
    pub characters: Option<i64>,
    pub characters_with_spaces: Option<i64>,
    pub lines: Option<i64>,
    pub paragraphs: Option<i64>,
}

impl DocumentStatistics {
    #[must_use]
    pub const fn of(app: &AppProperties) -> Self {
        Self {
            pages: app.pages,
            words: app.words,
            characters: app.characters,
            characters_with_spaces: app.characters_with_spaces,
            lines: app.lines,
            paragraphs: app.paragraphs,
        }
    }
}

pub const STALE_STATISTICS: &str = "docx.export.stale.statistics";

pub fn export_package_with_options(
    document: &Document,
    media: &BTreeMap<String, Vec<u8>>,
    retained_parts: &RetainedParts,
    kind: PackageKind,
    options: ExportOptions,
) -> Result<DocxExport, ExportError> {
    let definitions = document.definitions();
    let mut reporter = Reporter::default();
    let available_media = available_media(definitions, media, &mut reporter);
    let id_tokens = IdTokens::new(definitions, &available_media);
    let generated_charts = generate_chart_parts(document, retained_parts, &mut reporter)?;
    let available_embedded = available_embedded_parts(retained_parts, &generated_charts);
    let embedded_rels =
        collect_embedded_rels([document.body()], &available_embedded, &mut reporter);
    let mut reserved_rel_ids: BTreeSet<String> = available_media
        .iter()
        .map(|(_, reference)| reference.relationship_id.clone())
        .collect();
    for (id, _, _, _) in &embedded_rels {
        reserved_rel_ids.insert(id.clone());
    }
    let doc_pr_ids = DocPrIds::default();
    let legacy_vml = LegacyVmlWrites::new(definitions);
    legacy_vml.enter_part("word/document.xml");
    let (document_xml, rels) = document_xml(
        document,
        &available_media,
        &available_embedded,
        reserved_rel_ids,
        &doc_pr_ids,
        &legacy_vml,
    )?;

    let mut extras: Vec<ExtraPart> = Vec::new();
    let mut font_rels: Vec<RelEntry> = Vec::new();
    let font_programs = crate::docs::export::font_programs::plan(definitions, media, &mut reporter);
    if !definitions.font_table.is_empty() || !font_programs.is_empty() {
        let (bytes, rels) = font_table_xml(
            &definitions.font_table,
            &font_programs,
            media,
            &mut reporter,
        )?;
        font_rels = rels;
        extras.push(ExtraPart::new(
            "word/fontTable.xml",
            FONT_TABLE_CT,
            FONT_TABLE_REL_TYPE,
            "fontTable.xml",
            bytes,
        ));
    }
    let has_embedded_fonts = !font_rels.is_empty();
    let retained_theme = retained_parts
        .theme
        .as_ref()
        .filter(|theme| theme.still_describes(definitions));
    if let Some(theme) = retained_theme {
        extras.push(ExtraPart::new(
            "word/theme/theme1.xml",
            THEME_CT,
            THEME_REL_TYPE,
            "theme/theme1.xml",
            theme.bytes.clone(),
        ));
    } else if definitions.font_scheme.is_some()
        || definitions.color_scheme.is_some()
        || definitions.format_scheme_xml.is_some()
    {
        extras.push(ExtraPart::new(
            "word/theme/theme1.xml",
            THEME_CT,
            THEME_REL_TYPE,
            "theme/theme1.xml",
            theme_xml(
                definitions.font_scheme.as_ref(),
                definitions.color_scheme.as_ref(),
                definitions.format_scheme_xml.as_deref(),
            )?,
        ));
    }
    if retained_theme.is_none()
        && let Some(theme) = &retained_parts.theme
    {
        for entry in &theme.unmodeled {
            let disposition = match entry.model_outcome() {
                ModelOutcome::Degraded => Disposition::DegradedNotRetained,
                _ => Disposition::OmittedNotRetained,
            };
            reporter.record_import_finding(
                &entry.feature,
                entry.location.clone(),
                disposition,
                entry.occurrences,
            );
        }
    }
    if !definitions.settings.is_default() {
        extras.push(ExtraPart::new(
            "word/settings.xml",
            SETTINGS_CT,
            SETTINGS_REL_TYPE,
            "settings.xml",
            settings_xml(&definitions.settings, &mut reporter)?,
        ));
    }
    if !definitions.styles.is_empty()
        || definitions.document_defaults.is_some()
        || definitions.latent_styles.is_some()
    {
        extras.push(ExtraPart::new(
            "word/styles.xml",
            STYLES_CT,
            STYLES_REL_TYPE,
            "styles.xml",
            styles_xml(
                &definitions.styles,
                definitions.document_defaults.as_ref(),
                definitions.latent_styles.as_ref(),
                &id_tokens,
            )?,
        ));
    }
    if !definitions.abstract_numbering.is_empty() || !definitions.numbering.is_empty() {
        let (bytes, own_media) = numbering_xml(
            &definitions.abstract_numbering,
            &definitions.numbering,
            &id_tokens,
            &available_media,
        )?;
        extras.push(
            ExtraPart::new(
                "word/numbering.xml",
                NUMBERING_CT,
                NUMBERING_REL_TYPE,
                "numbering.xml",
                bytes,
            )
            .with_own_media(own_media),
        );
    }
    if !definitions.footnotes.is_empty() {
        let own_embedded = collect_embedded_rels(
            definitions
                .footnotes
                .iter()
                .map(|(_, note)| note.blocks.as_slice()),
            &available_embedded,
            &mut reporter,
        );
        legacy_vml.enter_part("word/footnotes.xml");
        let (bytes, own_rels, own_media) = notes_xml(
            "w:footnotes",
            "w:footnote",
            &definitions.footnotes,
            definitions,
            &available_media,
            &SurfaceEmbedded {
                available: &available_embedded,
                own: &own_embedded,
            },
            &doc_pr_ids,
            &legacy_vml,
        )?;
        extras.push(
            ExtraPart::new(
                "word/footnotes.xml",
                FOOTNOTES_CT,
                FOOTNOTES_REL_TYPE,
                "footnotes.xml",
                bytes,
            )
            .with_own_rels(own_rels)
            .with_own_media(own_media)
            .with_own_embedded(own_embedded),
        );
    }
    if !definitions.endnotes.is_empty() {
        let own_embedded = collect_embedded_rels(
            definitions
                .endnotes
                .iter()
                .map(|(_, note)| note.blocks.as_slice()),
            &available_embedded,
            &mut reporter,
        );
        legacy_vml.enter_part("word/endnotes.xml");
        let (bytes, own_rels, own_media) = notes_xml(
            "w:endnotes",
            "w:endnote",
            &definitions.endnotes,
            definitions,
            &available_media,
            &SurfaceEmbedded {
                available: &available_embedded,
                own: &own_embedded,
            },
            &doc_pr_ids,
            &legacy_vml,
        )?;
        extras.push(
            ExtraPart::new(
                "word/endnotes.xml",
                ENDNOTES_CT,
                ENDNOTES_REL_TYPE,
                "endnotes.xml",
                bytes,
            )
            .with_own_rels(own_rels)
            .with_own_media(own_media)
            .with_own_embedded(own_embedded),
        );
    }
    if !definitions.comments.is_empty() {
        let own_embedded = collect_embedded_rels(
            definitions
                .comments
                .iter()
                .map(|(_, comment)| comment.blocks.as_slice()),
            &available_embedded,
            &mut reporter,
        );
        legacy_vml.enter_part("word/comments.xml");
        let (bytes, own_rels, own_media) = comments_xml(
            &definitions.comments,
            definitions,
            &available_media,
            &SurfaceEmbedded {
                available: &available_embedded,
                own: &own_embedded,
            },
            &doc_pr_ids,
            &legacy_vml,
        )?;
        extras.push(
            ExtraPart::new(
                "word/comments.xml",
                COMMENTS_CT,
                COMMENTS_REL_TYPE,
                "comments.xml",
                bytes,
            )
            .with_own_rels(own_rels)
            .with_own_media(own_media)
            .with_own_embedded(own_embedded),
        );
        if let Some(bytes) = comments_extended_xml(&definitions.comments)? {
            extras.push(ExtraPart::new(
                "word/commentsExtended.xml",
                COMMENTS_EXTENDED_CT,
                COMMENTS_EXTENDED_REL_TYPE,
                "commentsExtended.xml",
                bytes,
            ));
        }
        if let Some(bytes) = comments_ids_xml(&definitions.comments)? {
            extras.push(ExtraPart::new(
                "word/commentsIds.xml",
                COMMENTS_IDS_CT,
                COMMENTS_IDS_REL_TYPE,
                "commentsIds.xml",
                bytes,
            ));
        }
    }
    if !definitions.people.is_empty() {
        extras.push(ExtraPart::new(
            "word/people.xml",
            PEOPLE_CT,
            PEOPLE_REL_TYPE,
            "people.xml",
            people_xml(&definitions.people)?,
        ));
    }
    let plan = watermark_plan(definitions, &available_media);
    let (referenced_headers, referenced_footers) = referenced_running_bodies(definitions);
    for _ in 0..plan.conflicts {
        reporter.record_construct(
            "docx.export.watermark.shared_header_conflict",
            "word/document.xml",
            "sectPr",
            None,
            Disposition::OmittedNotRetained,
        );
    }
    for _ in 0..plan.unwritable {
        reporter.record_construct(
            "docx.export.watermark.missing_picture_bytes",
            "word/document.xml",
            "sectPr",
            Some("watermark"),
            Disposition::OmittedNotRetained,
        );
    }
    for (region, orphans) in [
        (
            "docx.export.header.unreferenced_dropped",
            definitions
                .headers
                .iter()
                .filter(|(id, _)| !referenced_headers.contains(id))
                .count(),
        ),
        (
            "docx.export.footer.unreferenced_dropped",
            definitions
                .footers
                .iter()
                .filter(|(id, _)| !referenced_footers.contains(id))
                .count(),
        ),
    ] {
        if orphans > 0 {
            reporter.record_construct(
                region,
                "word/document.xml",
                "sectPr",
                None,
                Disposition::OmittedNotRetained,
            );
        }
    }
    let mut header_parts = 0usize;
    for (index, (id, header)) in definitions
        .headers
        .iter()
        .filter(|(id, _)| referenced_headers.contains(id))
        .enumerate()
    {
        let part_name = format!("word/header{}.xml", index + 1);
        let owner = plan.in_header.get(id).and_then(|section_id| {
            definitions
                .sections
                .iter()
                .position(|section| section.id == *section_id)
        });
        let shape = owner.and_then(|position| {
            watermark_shape(
                &definitions.sections[position],
                position + 1,
                &available_media,
            )
        });
        let own_embedded = collect_embedded_rels(
            [header.blocks.as_slice()],
            &available_embedded,
            &mut reporter,
        );
        legacy_vml.enter_part(&part_name);
        let (bytes, own_rels, own_media) = header_footer_xml(
            "w:hdr",
            &header.blocks,
            definitions,
            &available_media,
            shape.as_ref(),
            &SurfaceEmbedded {
                available: &available_embedded,
                own: &own_embedded,
            },
            &doc_pr_ids,
            &legacy_vml,
        )?;
        extras.push(
            ExtraPart::new(
                &part_name,
                HEADER_CT,
                HEADER_REL_TYPE,
                &format!("header{}.xml", index + 1),
                bytes,
            )
            .with_rel_id(hf_rel_id(*id))
            .with_own_rels(own_rels)
            .with_own_media(own_media)
            .with_own_embedded(own_embedded),
        );
        header_parts = index + 1;
    }
    for (offset, synth) in plan.synthesized.iter().enumerate() {
        let number = header_parts + offset + 1;
        let part_name = format!("word/header{number}.xml");
        let Some(position) = definitions
            .sections
            .iter()
            .position(|section| section.id == synth.section)
        else {
            continue;
        };
        let Some(shape) = watermark_shape(
            &definitions.sections[position],
            position + 1,
            &available_media,
        ) else {
            continue;
        };
        legacy_vml.enter_part(&part_name);
        let (bytes, own_rels, own_media) = header_footer_xml(
            "w:hdr",
            &[],
            definitions,
            &available_media,
            Some(&shape),
            &SurfaceEmbedded {
                available: &available_embedded,
                own: &[],
            },
            &doc_pr_ids,
            &legacy_vml,
        )?;
        extras.push(
            ExtraPart::new(
                &part_name,
                HEADER_CT,
                HEADER_REL_TYPE,
                &format!("header{number}.xml"),
                bytes,
            )
            .with_rel_id(synth.rel_id.clone())
            .with_own_rels(own_rels)
            .with_own_media(own_media),
        );
    }
    for (index, (id, footer)) in definitions
        .footers
        .iter()
        .filter(|(id, _)| referenced_footers.contains(id))
        .enumerate()
    {
        let own_embedded = collect_embedded_rels(
            [footer.blocks.as_slice()],
            &available_embedded,
            &mut reporter,
        );
        legacy_vml.enter_part(&format!("word/footer{}.xml", index + 1));
        let (bytes, own_rels, own_media) = header_footer_xml(
            "w:ftr",
            &footer.blocks,
            definitions,
            &available_media,
            None,
            &SurfaceEmbedded {
                available: &available_embedded,
                own: &own_embedded,
            },
            &doc_pr_ids,
            &legacy_vml,
        )?;
        extras.push(
            ExtraPart::new(
                &format!("word/footer{}.xml", index + 1),
                FOOTER_CT,
                FOOTER_REL_TYPE,
                &format!("footer{}.xml", index + 1),
                bytes,
            )
            .with_rel_id(hf_rel_id(*id))
            .with_own_rels(own_rels)
            .with_own_media(own_media)
            .with_own_embedded(own_embedded),
        );
    }

    legacy_vml.report(&mut reporter);

    let docprops = docprop_parts(document, options.stale_statistics, &mut reporter)?;

    let mut parts = PackageParts::default();
    parts.push(
        "[Content_Types].xml".to_owned(),
        content_types_xml(
            &extras,
            &docprops,
            &available_media,
            has_embedded_fonts,
            retained_parts,
            &generated_charts,
            kind,
        )?,
    );
    parts.push(
        "_rels/.rels".to_owned(),
        root_rels_xml(&docprops, retained_parts)?,
    );
    parts.push("word/document.xml".to_owned(), document_xml);
    parts.push(
        "word/_rels/document.xml.rels".to_owned(),
        document_rels_xml(
            &rels,
            &extras,
            &part_media(document.body(), &available_media),
            &embedded_rels,
            retained_parts,
        )?,
    );
    for docprop in &docprops {
        parts.push(docprop.part_name.to_owned(), docprop.bytes.clone());
    }
    for extra in extras {
        if !extra.own_rels.is_empty()
            || !extra.own_media.is_empty()
            || !extra.own_embedded.is_empty()
        {
            parts.push(
                rels_part_name(&extra.part_name),
                part_rels_xml(&extra.own_rels, &extra.own_media, &extra.own_embedded)?,
            );
        }
        parts.push(extra.part_name, extra.bytes);
    }
    if let Some(target) = &document.definitions().settings.attached_template {
        parts.push(
            "word/_rels/settings.xml.rels".to_owned(),
            attached_template_rels_xml(target)?,
        );
    }
    let superseded: BTreeSet<String> = generated_charts
        .iter()
        .flat_map(|generated| generated.supersedes.iter().cloned())
        .collect();
    for generated in generated_charts {
        if let Some((rels_name, rels_bytes)) = generated.rels {
            parts.push(rels_name, rels_bytes);
        }
        if let Some(workbook) = generated.workbook {
            parts.push(workbook.part_name, workbook.bytes);
        }
        parts.push(generated.part_name, generated.bytes);
    }
    for retained in &retained_parts.parts {
        if superseded.contains(&retained.part_name) {
            continue;
        }
        if let Some(rels) = &retained.rels {
            parts.push(rels.part_name.clone(), rels.bytes.clone());
        }
        parts.push(retained.part_name.clone(), retained.bytes.clone());
    }
    for (_, reference) in available_media.iter() {
        let bytes = media
            .get(&reference.part_name)
            .cloned()
            .expect("available_media only holds references whose bytes are present");
        parts.push(reference.part_name.clone(), bytes);
    }
    if has_embedded_fonts {
        parts.push(
            "word/_rels/fontTable.xml.rels".to_owned(),
            font_rels_xml(&font_rels)?,
        );
        for font in &definitions.font_table {
            for (_, face) in font.embedded.faces() {
                if is_writable_part_name(&face.part_name, true)
                    && let Some(bytes) = media.get(&face.part_name)
                {
                    parts.push(face.part_name.clone(), bytes.clone());
                }
            }
        }
        for program in &font_programs {
            parts.push(program.part_name.clone(), program.bytes.clone());
        }
    }

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(DateTime::default());
    for (name, bytes) in parts.into_ordered() {
        writer
            .start_file(name, options)
            .map_err(|_| ExportError::Package)?;
        writer.write_all(&bytes).map_err(|_| ExportError::Package)?;
    }
    Ok(DocxExport {
        bytes: writer
            .finish()
            .map_err(|_| ExportError::Package)?
            .into_inner(),
        report: reporter.finish(),
    })
}

fn available_media(
    definitions: &Definitions,
    media: &BTreeMap<String, Vec<u8>>,
    reporter: &mut Reporter,
) -> DefinitionMap<MediaId, MediaReference> {
    let mut available = DefinitionMap::default();
    for (id, reference) in definitions.media.iter() {
        if !is_writable_part_name(&reference.part_name, true) {
            reporter.record_part(
                "docx.export.media.invalid_part_name",
                &reference.part_name,
                Disposition::OmittedNotRetained,
            );
        } else if media.contains_key(&reference.part_name) {
            available.insert(*id, reference.clone());
        } else {
            reporter.record_part(
                "docx.export.media.missing_bytes",
                &reference.part_name,
                Disposition::OmittedNotRetained,
            );
        }
    }
    available
}

fn available_embedded_parts(
    retained_parts: &RetainedParts,
    generated_charts: &[GeneratedChartPart],
) -> BTreeSet<String> {
    retained_parts
        .parts
        .iter()
        .map(|part| part.part_name.clone())
        .chain(
            generated_charts
                .iter()
                .map(|generated| generated.part_name.clone()),
        )
        .collect()
}

#[derive(Default)]
struct PackageParts {
    ordered: Vec<(String, Vec<u8>)>,
    seen: BTreeSet<String>,
}

impl PackageParts {
    fn push(&mut self, name: String, bytes: Vec<u8>) {
        if self.seen.insert(name.clone()) {
            self.ordered.push((name, bytes));
        }
    }

    fn into_ordered(self) -> Vec<(String, Vec<u8>)> {
        self.ordered
    }
}

pub(crate) fn new_writer() -> Writer<Cursor<Vec<u8>>> {
    Writer::new(Cursor::new(Vec::new()))
}

pub(crate) fn finish(writer: Writer<Cursor<Vec<u8>>>) -> Vec<u8> {
    writer.into_inner().into_inner()
}

pub(crate) fn start<'a>(name: &'a str) -> BytesStart<'a> {
    BytesStart::new(name)
}

fn declare_fold_namespaces(element: &mut BytesStart<'_>) {
    element.push_attribute(("xmlns:w15", W15_NS));
    element.push_attribute(("xmlns:mc", MC_NS));
    element.push_attribute(("mc:Ignorable", "w15"));
}

fn content_types_xml(
    extras: &[ExtraPart],
    docprops: &[DocPropPart],
    media: &DefinitionMap<MediaId, MediaReference>,
    has_embedded_fonts: bool,
    retained_parts: &RetainedParts,
    generated_charts: &[GeneratedChartPart],
    kind: PackageKind,
) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut types = start("Types");
    types.push_attribute(("xmlns", CT_NS));
    w.write_event(Event::Start(types)).map_err(pkg)?;
    for (ext, ct) in [
        (
            "rels",
            "application/vnd.openxmlformats-package.relationships+xml",
        ),
        ("xml", "application/xml"),
    ] {
        let mut d = start("Default");
        d.push_attribute(("Extension", ext));
        d.push_attribute(("ContentType", ct));
        w.write_event(Event::Empty(d)).map_err(pkg)?;
    }
    let mut media_defaults: BTreeMap<String, &str> = BTreeMap::new();
    for (_, reference) in media.iter() {
        media_defaults
            .entry(media_extension(&reference.part_name))
            .or_insert(reference.media_type.as_str());
    }
    for (ext, ct) in media_defaults {
        let mut d = start("Default");
        d.push_attribute(("Extension", ext.as_str()));
        d.push_attribute(("ContentType", ct));
        w.write_event(Event::Empty(d)).map_err(pkg)?;
    }
    if has_embedded_fonts {
        let mut d = start("Default");
        d.push_attribute(("Extension", "odttf"));
        d.push_attribute(("ContentType", OBFUSCATED_FONT_CT));
        w.write_event(Event::Empty(d)).map_err(pkg)?;
    }
    let mut over = start("Override");
    over.push_attribute(("PartName", "/word/document.xml"));
    over.push_attribute((
        "ContentType",
        match kind {
            PackageKind::Document => DOC_CT,
            PackageKind::Template => TEMPLATE_CT,
        },
    ));
    w.write_event(Event::Empty(over)).map_err(pkg)?;
    for extra in extras {
        let part_name = format!("/{}", extra.part_name);
        let mut over = start("Override");
        over.push_attribute(("PartName", part_name.as_str()));
        over.push_attribute(("ContentType", extra.content_type));
        w.write_event(Event::Empty(over)).map_err(pkg)?;
    }
    for docprop in docprops {
        let part_name = format!("/{}", docprop.part_name);
        let mut over = start("Override");
        over.push_attribute(("PartName", part_name.as_str()));
        over.push_attribute(("ContentType", docprop.content_type));
        w.write_event(Event::Empty(over)).map_err(pkg)?;
    }
    let mut superseded: BTreeSet<&str> = BTreeSet::new();
    for generated in generated_charts {
        let part_name = format!("/{}", generated.part_name);
        let mut over = start("Override");
        over.push_attribute(("PartName", part_name.as_str()));
        over.push_attribute(("ContentType", generated.content_type));
        w.write_event(Event::Empty(over)).map_err(pkg)?;
        if let Some(workbook) = &generated.workbook {
            let part_name = format!("/{}", workbook.part_name);
            let mut over = start("Override");
            over.push_attribute(("PartName", part_name.as_str()));
            over.push_attribute(("ContentType", WORKBOOK_CT));
            w.write_event(Event::Empty(over)).map_err(pkg)?;
        }
        superseded.extend(generated.supersedes.iter().map(String::as_str));
    }
    for retained in &retained_parts.parts {
        if superseded.contains(retained.part_name.as_str()) {
            continue;
        }
        let Some(content_type) = &retained.content_type else {
            continue;
        };
        let part_name = format!("/{}", retained.part_name);
        let mut over = start("Override");
        over.push_attribute(("PartName", part_name.as_str()));
        over.push_attribute(("ContentType", content_type.as_str()));
        w.write_event(Event::Empty(over)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("Types")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn root_rels_xml(
    docprops: &[DocPropPart],
    retained_parts: &RetainedParts,
) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut rels = start("Relationships");
    rels.push_attribute(("xmlns", REL_NS));
    w.write_event(Event::Start(rels)).map_err(pkg)?;
    let mut rel = start("Relationship");
    rel.push_attribute(("Id", "rId1"));
    rel.push_attribute(("Type", DOC_REL_TYPE));
    rel.push_attribute(("Target", "word/document.xml"));
    w.write_event(Event::Empty(rel)).map_err(pkg)?;
    for (index, docprop) in docprops.iter().enumerate() {
        let id = format!("rId{}", index + 2);
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", id.as_str()));
        rel.push_attribute(("Type", docprop.rel_type));
        rel.push_attribute(("Target", docprop.target));
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    write_retained_relationships(&mut w, retained_parts, RelationshipOwner::Root)?;
    w.write_event(Event::End(BytesEnd::new("Relationships")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn write_retained_relationships(
    w: &mut Writer<Cursor<Vec<u8>>>,
    retained_parts: &RetainedParts,
    owner: RelationshipOwner,
) -> Result<(), ExportError> {
    let mut next = 0_u32;
    for relationship in &retained_parts.relationships {
        if relationship.owner != owner {
            continue;
        }
        next += 1;
        let id = format!("rIdOp{next}");
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", id.as_str()));
        rel.push_attribute(("Type", relationship.relationship_type.as_str()));
        rel.push_attribute(("Target", relationship.target.as_str()));
        if relationship.external {
            rel.push_attribute(("TargetMode", "External"));
        }
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    Ok(())
}

fn docprop_parts(
    document: &Document,
    stale_statistics: Option<DocumentStatistics>,
    reporter: &mut Reporter,
) -> Result<Vec<DocPropPart>, ExportError> {
    let mut parts = Vec::new();
    let Some(properties) = document.properties() else {
        return Ok(parts);
    };
    if !properties.core.is_empty() {
        parts.push(DocPropPart {
            part_name: "docProps/core.xml",
            content_type: CORE_PROPS_CT,
            rel_type: CORE_PROPS_REL_TYPE,
            target: "docProps/core.xml",
            bytes: core_properties_xml(&properties.core)?,
        });
    }
    if !properties.app.is_empty() {
        parts.push(DocPropPart {
            part_name: "docProps/app.xml",
            content_type: APP_PROPS_CT,
            rel_type: APP_PROPS_REL_TYPE,
            target: "docProps/app.xml",
            bytes: app_properties_xml(&properties.app, stale_statistics, reporter)?,
        });
    }
    if !properties.custom.is_empty() {
        parts.push(DocPropPart {
            part_name: "docProps/custom.xml",
            content_type: CUSTOM_PROPS_CT,
            rel_type: CUSTOM_PROPS_REL_TYPE,
            target: "docProps/custom.xml",
            bytes: custom_properties_xml(&properties.custom)?,
        });
    }
    Ok(parts)
}

fn write_text_element(
    w: &mut Writer<Cursor<Vec<u8>>>,
    tag: &str,
    value: &str,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start(tag))).map_err(pkg)?;
    if !value.is_empty() {
        w.write_event(Event::Text(BytesText::new(value)))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
    Ok(())
}

fn core_properties_xml(core: &CoreProperties) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut root = start("cp:coreProperties");
    root.push_attribute(("xmlns:cp", CP_NS));
    root.push_attribute(("xmlns:dc", DC_NS));
    root.push_attribute(("xmlns:dcterms", DCTERMS_NS));
    root.push_attribute(("xmlns:dcmitype", DCMITYPE_NS));
    root.push_attribute(("xmlns:xsi", XSI_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for (value, tag) in [
        (&core.title, "dc:title"),
        (&core.subject, "dc:subject"),
        (&core.creator, "dc:creator"),
        (&core.keywords, "cp:keywords"),
        (&core.description, "dc:description"),
        (&core.last_modified_by, "cp:lastModifiedBy"),
        (&core.revision, "cp:revision"),
    ] {
        if let Some(value) = value {
            write_text_element(&mut w, tag, value)?;
        }
    }
    for (value, tag) in [
        (&core.created, "dcterms:created"),
        (&core.modified, "dcterms:modified"),
    ] {
        if let Some(value) = value {
            let mut element = start(tag);
            element.push_attribute(("xsi:type", "dcterms:W3CDTF"));
            w.write_event(Event::Start(element)).map_err(pkg)?;
            if !value.is_empty() {
                w.write_event(Event::Text(BytesText::new(value)))
                    .map_err(pkg)?;
            }
            w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
        }
    }
    for (value, tag) in [
        (&core.last_printed, "cp:lastPrinted"),
        (&core.category, "cp:category"),
        (&core.content_status, "cp:contentStatus"),
        (&core.language, "dc:language"),
        (&core.version, "cp:version"),
    ] {
        if let Some(value) = value {
            write_text_element(&mut w, tag, value)?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("cp:coreProperties")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn app_properties_xml(
    app: &AppProperties,
    stale_statistics: Option<DocumentStatistics>,
    reporter: &mut Reporter,
) -> Result<Vec<u8>, ExportError> {
    let stale = stale_statistics.unwrap_or_default();
    let current = |value: Option<i64>, source: Option<i64>| {
        if stale_statistics.is_some() && value.is_some() && value == source {
            None
        } else {
            value
        }
    };
    let pages = current(app.pages, stale.pages);
    let words = current(app.words, stale.words);
    let characters = current(app.characters, stale.characters);
    let characters_with_spaces = current(app.characters_with_spaces, stale.characters_with_spaces);
    let lines = current(app.lines, stale.lines);
    let paragraphs = current(app.paragraphs, stale.paragraphs);
    let dropped = [
        (app.pages, pages),
        (app.words, words),
        (app.characters, characters),
        (app.characters_with_spaces, characters_with_spaces),
        (app.lines, lines),
        (app.paragraphs, paragraphs),
    ]
    .iter()
    .any(|(model, written)| model.is_some() && written.is_none());
    if dropped {
        reporter.record_part(
            STALE_STATISTICS,
            "docProps/app.xml",
            Disposition::OmittedNotRetained,
        );
    }
    let mut w = new_writer();
    let mut root = start("Properties");
    root.push_attribute(("xmlns", EXT_PROPS_NS));
    root.push_attribute(("xmlns:vt", VT_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for (value, tag) in [
        (&app.template, "Template"),
        (&app.manager, "Manager"),
        (&app.company, "Company"),
    ] {
        if let Some(value) = value {
            write_text_element(&mut w, tag, value)?;
        }
    }
    for (value, tag) in [
        (pages, "Pages"),
        (words, "Words"),
        (characters, "Characters"),
        (lines, "Lines"),
        (paragraphs, "Paragraphs"),
        (app.total_time, "TotalTime"),
    ] {
        if let Some(value) = value {
            write_text_element(&mut w, tag, &value.to_string())?;
        }
    }
    if let Some(value) = app.doc_security {
        write_text_element(&mut w, "DocSecurity", &value.to_string())?;
    }
    if let Some(value) = app.scale_crop {
        write_text_element(&mut w, "ScaleCrop", bool_token(value))?;
    }
    if !app.heading_pairs.is_empty() {
        w.write_event(Event::Start(start("HeadingPairs")))
            .map_err(pkg)?;
        let mut vector = start("vt:vector");
        vector.push_attribute(("size", (app.heading_pairs.len() * 2).to_string().as_str()));
        vector.push_attribute(("baseType", "variant"));
        w.write_event(Event::Start(vector)).map_err(pkg)?;
        for pair in &app.heading_pairs {
            w.write_event(Event::Start(start("vt:variant")))
                .map_err(pkg)?;
            write_text_element(&mut w, "vt:lpstr", &pair.name)?;
            w.write_event(Event::End(BytesEnd::new("vt:variant")))
                .map_err(pkg)?;
            w.write_event(Event::Start(start("vt:variant")))
                .map_err(pkg)?;
            write_text_element(&mut w, "vt:i4", &pair.count.to_string())?;
            w.write_event(Event::End(BytesEnd::new("vt:variant")))
                .map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new("vt:vector")))
            .map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("HeadingPairs")))
            .map_err(pkg)?;
    }
    if !app.titles_of_parts.is_empty() {
        w.write_event(Event::Start(start("TitlesOfParts")))
            .map_err(pkg)?;
        let mut vector = start("vt:vector");
        vector.push_attribute(("size", app.titles_of_parts.len().to_string().as_str()));
        vector.push_attribute(("baseType", "lpstr"));
        w.write_event(Event::Start(vector)).map_err(pkg)?;
        for title in &app.titles_of_parts {
            write_text_element(&mut w, "vt:lpstr", title)?;
        }
        w.write_event(Event::End(BytesEnd::new("vt:vector")))
            .map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("TitlesOfParts")))
            .map_err(pkg)?;
    }
    if let Some(value) = app.links_up_to_date {
        write_text_element(&mut w, "LinksUpToDate", bool_token(value))?;
    }
    if let Some(value) = characters_with_spaces {
        write_text_element(&mut w, "CharactersWithSpaces", &value.to_string())?;
    }
    if let Some(value) = app.shared_doc {
        write_text_element(&mut w, "SharedDoc", bool_token(value))?;
    }
    if let Some(value) = &app.hyperlink_base {
        write_text_element(&mut w, "HyperlinkBase", value)?;
    }
    if let Some(value) = app.hyperlinks_changed {
        write_text_element(&mut w, "HyperlinksChanged", bool_token(value))?;
    }
    if let Some(value) = &app.application {
        write_text_element(&mut w, "Application", value)?;
    }
    if let Some(value) = &app.app_version {
        write_text_element(&mut w, "AppVersion", value)?;
    }
    w.write_event(Event::End(BytesEnd::new("Properties")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn custom_properties_xml(custom: &[CustomProperty]) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut root = start("Properties");
    root.push_attribute(("xmlns", CUSTOM_PROPS_NS));
    root.push_attribute(("xmlns:vt", VT_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for (index, property) in custom.iter().enumerate() {
        let mut element = start("property");
        element.push_attribute(("fmtid", CUSTOM_PROPS_FMTID));
        element.push_attribute(("pid", (index + 2).to_string().as_str()));
        element.push_attribute(("name", property.name.as_str()));
        w.write_event(Event::Start(element)).map_err(pkg)?;
        let (tag, value) = custom_value_tag(&property.value);
        write_text_element(&mut w, &format!("vt:{tag}"), &value)?;
        w.write_event(Event::End(BytesEnd::new("property")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("Properties")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn custom_value_tag(value: &CustomValue) -> (String, String) {
    match value {
        CustomValue::Text { value } => ("lpwstr".to_owned(), value.clone()),
        CustomValue::I4 { value } => ("i4".to_owned(), value.to_string()),
        CustomValue::R8 { value } => ("r8".to_owned(), value.clone()),
        CustomValue::Bool { value } => ("bool".to_owned(), bool_token(*value).to_owned()),
        CustomValue::FileTime { value } => ("filetime".to_owned(), value.clone()),
        CustomValue::Other { kind, value } => (kind.clone(), value.clone()),
    }
}

const fn bool_token(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

fn document_rels_xml(
    entries: &[RelEntry],
    extras: &[ExtraPart],
    media: &[MediaRel],
    embedded_rels: &[EmbeddedRelEntry],
    retained_parts: &RetainedParts,
) -> Result<Vec<u8>, ExportError> {
    let has_retained_document_rels = retained_parts
        .relationships
        .iter()
        .any(|relationship| relationship.owner == RelationshipOwner::Document);
    let mut w = new_writer();
    let mut rels = start("Relationships");
    rels.push_attribute(("xmlns", REL_NS));
    if entries.is_empty()
        && extras.is_empty()
        && media.is_empty()
        && embedded_rels.is_empty()
        && !has_retained_document_rels
    {
        w.write_event(Event::Empty(rels)).map_err(pkg)?;
        return Ok(finish(w));
    }
    w.write_event(Event::Start(rels)).map_err(pkg)?;
    for (id, url) in entries {
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", id.as_str()));
        rel.push_attribute(("Type", HYPERLINK_REL_TYPE));
        rel.push_attribute(("Target", url.as_str()));
        rel.push_attribute(("TargetMode", "External"));
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    let mut reserved: BTreeSet<String> = entries.iter().map(|(id, _)| id.clone()).collect();
    for (id, target) in media {
        reserved.insert(id.clone());
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", id.as_str()));
        rel.push_attribute(("Type", IMAGE_REL_TYPE));
        rel.push_attribute(("Target", target.as_str()));
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    for (id, relationship_type, target, _) in embedded_rels {
        reserved.insert(id.clone());
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", id.as_str()));
        rel.push_attribute(("Type", relationship_type.as_str()));
        rel.push_attribute(("Target", target.as_str()));
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    let mut next = entries.len();
    for extra in extras {
        let id = match &extra.rel_id {
            Some(id) => id.clone(),
            None => loop {
                next += 1;
                let id = format!("rId{next}");
                if !reserved.contains(&id) {
                    break id;
                }
            },
        };
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", id.as_str()));
        rel.push_attribute(("Type", extra.rel_type));
        rel.push_attribute(("Target", extra.target.as_str()));
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    write_retained_relationships(&mut w, retained_parts, RelationshipOwner::Document)?;
    w.write_event(Event::End(BytesEnd::new("Relationships")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn rels_part_name(part_name: &str) -> String {
    match part_name.rfind('/') {
        Some(slash) => format!(
            "{}/_rels/{}.rels",
            &part_name[..slash],
            &part_name[slash + 1..]
        ),
        None => format!("_rels/{part_name}.rels"),
    }
}

fn part_rels_xml(
    entries: &[RelEntry],
    media: &[(String, String)],
    embedded: &[EmbeddedRelEntry],
) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut rels = start("Relationships");
    rels.push_attribute(("xmlns", REL_NS));
    w.write_event(Event::Start(rels)).map_err(pkg)?;
    for (id, target) in media {
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", id.as_str()));
        rel.push_attribute(("Type", IMAGE_REL_TYPE));
        rel.push_attribute(("Target", target.as_str()));
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    for (id, rel_type, target, _part_name) in embedded {
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", id.as_str()));
        rel.push_attribute(("Type", rel_type.as_str()));
        rel.push_attribute(("Target", target.as_str()));
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    for (id, url) in entries {
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", id.as_str()));
        rel.push_attribute(("Type", HYPERLINK_REL_TYPE));
        rel.push_attribute(("Target", url.as_str()));
        rel.push_attribute(("TargetMode", "External"));
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("Relationships")))
        .map_err(pkg)?;
    Ok(finish(w))
}

#[allow(clippy::too_many_arguments)]
fn notes_xml(
    root: &str,
    item: &str,
    notes: &DefinitionMap<NoteId, Note>,
    defs: &Definitions,
    available_media: &DefinitionMap<MediaId, MediaReference>,
    surface: &SurfaceEmbedded<'_>,
    doc_pr_ids: &DocPrIds,
    legacy: &LegacyVmlWrites,
) -> Result<PartWithRels, ExportError> {
    let mut w = new_writer();
    let mut own_media: Vec<MediaRel> = Vec::new();
    for (_, note) in notes.iter() {
        for entry in part_media(&note.blocks, available_media) {
            if !own_media.iter().any(|(id, _)| *id == entry.0) {
                own_media.push(entry);
            }
        }
    }
    let mut ctx = Ctx {
        defs,
        media: available_media,
        embedded_parts: Some(surface.available),
        rels: RelBuilder::new(surface.reserved(&own_media)),
        tokens: IdTokens::new(defs, available_media),
        doc_pr_ids,
        legacy,
    };
    let mut r = start(root);
    r.push_attribute(("xmlns:w", W_NS));
    r.push_attribute(("xmlns:r", R_NS));
    declare_fold_namespaces(&mut r);
    w.write_event(Event::Start(r)).map_err(pkg)?;
    for (id, note) in notes.iter() {
        let mut el = start(item);
        el.push_attribute(("w:id", ctx.tokens.note(*id).as_str()));
        w.write_event(Event::Start(el)).map_err(pkg)?;
        for block in &note.blocks {
            write_block(&mut w, block, &mut ctx)?;
        }
        w.write_event(Event::End(BytesEnd::new(item)))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new(root)))
        .map_err(pkg)?;
    Ok((finish(w), ctx.rels.entries, own_media))
}

fn comments_xml(
    comments: &DefinitionMap<CommentId, Comment>,
    defs: &Definitions,
    available_media: &DefinitionMap<MediaId, MediaReference>,
    surface: &SurfaceEmbedded<'_>,
    doc_pr_ids: &DocPrIds,
    legacy: &LegacyVmlWrites,
) -> Result<PartWithRels, ExportError> {
    let mut w = new_writer();
    let mut own_media: Vec<MediaRel> = Vec::new();
    for (_, comment) in comments.iter() {
        for entry in part_media(&comment.blocks, available_media) {
            if !own_media.iter().any(|(id, _)| *id == entry.0) {
                own_media.push(entry);
            }
        }
    }
    let mut ctx = Ctx {
        defs,
        media: available_media,
        embedded_parts: Some(surface.available),
        rels: RelBuilder::new(surface.reserved(&own_media)),
        tokens: IdTokens::new(defs, available_media),
        doc_pr_ids,
        legacy,
    };
    let mut r = start("w:comments");
    r.push_attribute(("xmlns:w", W_NS));
    r.push_attribute(("xmlns:r", R_NS));
    r.push_attribute(("xmlns:w14", W14_NS));
    declare_fold_namespaces(&mut r);
    w.write_event(Event::Start(r)).map_err(pkg)?;
    for (id, comment) in comments.iter() {
        let mut el = start("w:comment");
        el.push_attribute(("w:id", ctx.tokens.comment(*id).as_str()));
        if let Some(author) = &comment.author {
            el.push_attribute(("w:author", author.as_str()));
        }
        if let Some(initials) = &comment.initials {
            el.push_attribute(("w:initials", initials.as_str()));
        }
        if let Some(date) = &comment.date {
            el.push_attribute(("w:date", date.as_str()));
        }
        w.write_event(Event::Start(el)).map_err(pkg)?;
        let anchor = comment
            .para_id
            .as_deref()
            .and_then(|_| comment.blocks.iter().rposition(is_paragraph));
        for (index, block) in comment.blocks.iter().enumerate() {
            match (block, anchor) {
                (BlockNode::Paragraph(paragraph), Some(anchor)) if anchor == index => {
                    write_paragraph(
                        &mut w,
                        &paragraph.properties,
                        &paragraph.inlines,
                        &mut ctx,
                        comment.para_id.as_deref(),
                        None,
                    )?;
                }
                _ => write_block(&mut w, block, &mut ctx)?,
            }
        }
        w.write_event(Event::End(BytesEnd::new("w:comment")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:comments")))
        .map_err(pkg)?;
    Ok((finish(w), ctx.rels.entries, own_media))
}

fn is_paragraph(block: &BlockNode) -> bool {
    matches!(block, BlockNode::Paragraph(_))
}

fn comments_extended_xml(
    comments: &DefinitionMap<CommentId, Comment>,
) -> Result<Option<Vec<u8>>, ExportError> {
    let has_threading = comments
        .iter()
        .any(|(_, comment)| comment.parent_para_id.is_some() || comment.done);
    if !has_threading {
        return Ok(None);
    }
    let mut w = new_writer();
    let mut root = start("w15:commentsEx");
    root.push_attribute(("xmlns:w15", W15_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for (_, comment) in comments.iter() {
        let Some(para_id) = comment.para_id.as_deref() else {
            continue;
        };
        if comment.parent_para_id.is_none() && !comment.done {
            continue;
        }
        let mut el = start("w15:commentEx");
        el.push_attribute(("w15:paraId", para_id));
        if let Some(parent) = comment.parent_para_id.as_deref() {
            el.push_attribute(("w15:paraIdParent", parent));
        }
        if comment.done {
            el.push_attribute(("w15:done", "1"));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w15:commentsEx")))
        .map_err(pkg)?;
    Ok(Some(finish(w)))
}

fn comments_ids_xml(
    comments: &DefinitionMap<CommentId, Comment>,
) -> Result<Option<Vec<u8>>, ExportError> {
    if comments
        .iter()
        .all(|(_, comment)| comment.para_id.is_none())
    {
        return Ok(None);
    }
    let mut w = new_writer();
    let mut root = start("w16cid:commentsIds");
    root.push_attribute(("xmlns:w16cid", W16CID_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for (_, comment) in comments.iter() {
        let Some(para_id) = comment.para_id.as_deref() else {
            continue;
        };
        let durable_id = comment.durable_id.as_deref().unwrap_or(para_id);
        let mut el = start("w16cid:commentId");
        el.push_attribute(("w16cid:paraId", para_id));
        el.push_attribute(("w16cid:durableId", durable_id));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w16cid:commentsIds")))
        .map_err(pkg)?;
    Ok(Some(finish(w)))
}

fn people_xml(people: &[Person]) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut root = start("w15:people");
    root.push_attribute(("xmlns:w15", W15_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for person in people {
        let mut el = start("w15:person");
        el.push_attribute(("w15:author", person.author.as_str()));
        match &person.presence {
            Some(presence) => {
                w.write_event(Event::Start(el)).map_err(pkg)?;
                let mut info = start("w15:presenceInfo");
                info.push_attribute(("w15:providerId", presence.provider_id.as_str()));
                info.push_attribute(("w15:userId", presence.user_id.as_str()));
                w.write_event(Event::Empty(info)).map_err(pkg)?;
                w.write_event(Event::End(BytesEnd::new("w15:person")))
                    .map_err(pkg)?;
            }
            None => {
                w.write_event(Event::Empty(el)).map_err(pkg)?;
            }
        }
    }
    w.write_event(Event::End(BytesEnd::new("w15:people")))
        .map_err(pkg)?;
    Ok(finish(w))
}

#[allow(clippy::too_many_arguments)]
fn header_footer_xml(
    root: &str,
    blocks: &[BlockNode],
    defs: &Definitions,
    available_media: &DefinitionMap<MediaId, MediaReference>,
    watermark: Option<&WatermarkShape<'_>>,
    surface: &SurfaceEmbedded<'_>,
    doc_pr_ids: &DocPrIds,
    legacy: &LegacyVmlWrites,
) -> Result<PartWithRels, ExportError> {
    let mut w = new_writer();
    let mut own_media = part_media(blocks, available_media);
    if let Some((rel_id, target)) = watermark.and_then(|shape| shape.image_rel.clone())
        && !own_media.iter().any(|(id, _)| *id == rel_id)
    {
        own_media.push((rel_id, target));
    }
    let mut ctx = Ctx {
        defs,
        media: available_media,
        embedded_parts: Some(surface.available),
        rels: RelBuilder::new(surface.reserved(&own_media)),
        tokens: IdTokens::new(defs, available_media),
        doc_pr_ids,
        legacy,
    };
    let mut r = start(root);
    r.push_attribute(("xmlns:w", W_NS));
    r.push_attribute(("xmlns:r", R_NS));
    r.push_attribute(("xmlns:w14", W14_NS));
    declare_fold_namespaces(&mut r);
    if watermark.is_some() {
        r.push_attribute(("xmlns:v", V_NS));
        r.push_attribute(("xmlns:o", O_NS));
    }
    w.write_event(Event::Start(r)).map_err(pkg)?;
    match (watermark, blocks.split_first()) {
        (Some(shape), Some((BlockNode::Paragraph(paragraph), rest))) => {
            write_paragraph(
                &mut w,
                &paragraph.properties,
                &paragraph.inlines,
                &mut ctx,
                None,
                Some(shape),
            )?;
            for block in rest {
                write_block(&mut w, block, &mut ctx)?;
            }
        }
        (Some(shape), _) => {
            w.write_event(Event::Start(start("w:p"))).map_err(pkg)?;
            write_watermark_run(&mut w, shape)?;
            w.write_event(Event::End(BytesEnd::new("w:p")))
                .map_err(pkg)?;
            for block in blocks {
                write_block(&mut w, block, &mut ctx)?;
            }
        }
        (None, _) => {
            for block in blocks {
                write_block(&mut w, block, &mut ctx)?;
            }
        }
    }
    w.write_event(Event::End(BytesEnd::new(root)))
        .map_err(pkg)?;
    Ok((finish(w), ctx.rels.entries, own_media))
}

fn hf_rel_id(id: HeaderFooterId) -> String {
    format!("rIdHf{}", id.node_id().as_u128())
}

fn hf_kind_token(kind: HeaderFooterKind) -> &'static str {
    match kind {
        HeaderFooterKind::Default => "default",
        HeaderFooterKind::First => "first",
        HeaderFooterKind::Even => "even",
    }
}

const WATERMARK_Z_INDEX: &str = "-251658752";

const WATERMARK_DIAGONAL_ROTATION: &str = "315";

const WATERMARK_FILL_OPACITY: &str = ".5";

const WATERMARK_WASHOUT_GAIN: &str = "19661f";
const WATERMARK_WASHOUT_BLACKLEVEL: &str = "22938f";

const WATERMARK_AUTO_FIT_FRACTION: f64 = 0.85;

const WATERMARK_AUTO_ASPECT: f64 = 2.0;

const WATERMARK_AVERAGE_ADVANCE_EM: f64 = 0.55;

const WATERMARK_LINE_HEIGHT_EM: f64 = 1.2;

const TWIPS_PER_POINT: f64 = 20.0;

fn referenced_running_bodies(
    defs: &Definitions,
) -> (BTreeSet<HeaderFooterId>, BTreeSet<HeaderFooterId>) {
    let mut headers = BTreeSet::new();
    let mut footers = BTreeSet::new();
    for section in &defs.sections {
        let mut boundary = Some(section);
        while let Some(current) = boundary {
            headers.extend(current.headers.iter().map(|href| href.reference));
            footers.extend(current.footers.iter().map(|fref| fref.reference));
            boundary = current
                .section_change
                .as_ref()
                .map(|change| change.prior.as_ref());
        }
    }
    (headers, footers)
}

struct SynthesizedWatermarkHeader {
    section: SectionId,
    kind: HeaderFooterKind,
    rel_id: String,
}

struct WatermarkPlan {
    in_header: BTreeMap<HeaderFooterId, SectionId>,
    synthesized: Vec<SynthesizedWatermarkHeader>,
    conflicts: usize,
    unwritable: usize,
}

fn watermark_header_rel_id(section: SectionId, kind: HeaderFooterKind) -> String {
    format!(
        "rIdWm{}{}",
        section.node_id().as_u128(),
        hf_kind_token(kind)
    )
}

fn watermark_plan(
    defs: &Definitions,
    available_media: &DefinitionMap<MediaId, MediaReference>,
) -> WatermarkPlan {
    let mut plan = WatermarkPlan {
        in_header: BTreeMap::new(),
        synthesized: Vec::new(),
        conflicts: 0,
        unwritable: 0,
    };
    for section in &defs.sections {
        let Some(watermark) = section.watermark.as_ref() else {
            continue;
        };
        if let WatermarkContent::Picture(picture) = &watermark.content
            && available_media.get(&picture.media).is_none()
        {
            plan.unwritable += 1;
            continue;
        }
        for reference in &section.headers {
            match plan.in_header.entry(reference.reference) {
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert(section.id);
                }
                std::collections::btree_map::Entry::Occupied(slot) => {
                    if *slot.get() != section.id {
                        plan.conflicts += 1;
                    }
                }
            }
        }
        for kind in [
            HeaderFooterKind::Default,
            HeaderFooterKind::First,
            HeaderFooterKind::Even,
        ] {
            let needed = match kind {
                HeaderFooterKind::Default => true,
                HeaderFooterKind::First => section.title_page == Some(true),
                HeaderFooterKind::Even => defs.settings.even_and_odd_headers,
            };
            if needed && !section.headers.iter().any(|href| href.kind == kind) {
                plan.synthesized.push(SynthesizedWatermarkHeader {
                    section: section.id,
                    kind,
                    rel_id: watermark_header_rel_id(section.id, kind),
                });
            }
        }
    }
    plan
}

struct WatermarkShape<'a> {
    watermark: &'a Watermark,
    shape_id: String,
    image_rel_id: Option<String>,
    image_rel: Option<MediaRel>,
    page_size: PageSize,
}

fn watermark_shape<'a>(
    section: &'a SectionBoundary,
    position: usize,
    available_media: &DefinitionMap<MediaId, MediaReference>,
) -> Option<WatermarkShape<'a>> {
    let watermark = section.watermark.as_ref()?;
    match &watermark.content {
        WatermarkContent::Text(_) => Some(WatermarkShape {
            watermark,
            shape_id: format!("PowerPlusWaterMarkObject{position}"),
            image_rel_id: None,
            image_rel: None,
            page_size: section.page_size,
        }),
        WatermarkContent::Picture(picture) => {
            let reference = available_media.get(&picture.media)?;
            Some(WatermarkShape {
                watermark,
                shape_id: format!("WordPictureWatermark{position}"),
                image_rel_id: Some(reference.relationship_id.clone()),
                image_rel: Some((
                    reference.relationship_id.clone(),
                    word_relative_target(&reference.part_name),
                )),
                page_size: section.page_size,
            })
        }
    }
}

fn watermark_page_pt(page_size: PageSize) -> (f64, f64) {
    (
        f64::from(page_size.width_twips) / TWIPS_PER_POINT,
        f64::from(page_size.height_twips) / TWIPS_PER_POINT,
    )
}

fn watermark_span_pt(layout: WatermarkLayout, page_size: PageSize) -> f64 {
    let (width, height) = watermark_page_pt(page_size);
    match layout {
        WatermarkLayout::Diagonal => width.hypot(height),
        WatermarkLayout::Horizontal => width,
    }
}

fn watermark_text_box_pt(
    text: &WatermarkText,
    layout: WatermarkLayout,
    page_size: PageSize,
) -> (f64, f64) {
    let span = watermark_span_pt(layout, page_size) * WATERMARK_AUTO_FIT_FRACTION;
    if let Some(shape_box) = text.shape_box {
        return (
            f64::from(shape_box.width_twips) / TWIPS_PER_POINT,
            f64::from(shape_box.height_twips) / TWIPS_PER_POINT,
        );
    }
    match text.size_half_points {
        None => (span, span / WATERMARK_AUTO_ASPECT),
        Some(half_points) => {
            let size_pt = f64::from(half_points) / 2.0;
            let glyphs = text.text.chars().count().max(1) as f64;
            let width = (glyphs * size_pt * WATERMARK_AVERAGE_ADVANCE_EM).min(span);
            (
                width.max(1.0),
                (size_pt * WATERMARK_LINE_HEIGHT_EM).max(1.0),
            )
        }
    }
}

fn watermark_picture_side_pt(scale_percent: Option<u32>, page_size: PageSize) -> f64 {
    let (width, height) = watermark_page_pt(page_size);
    let shorter = width.min(height);
    match scale_percent {
        Some(percent) => shorter * f64::from(percent) / 100.0,
        None => shorter * WATERMARK_AUTO_FIT_FRACTION,
    }
    .max(1.0)
}

fn watermark_style(shape: &WatermarkShape<'_>, width_pt: f64, height_pt: f64) -> String {
    let mut style = format!(
        "position:absolute;margin-left:0;margin-top:0;width:{width_pt:.2}pt;height:{height_pt:.2}pt"
    );
    if shape.watermark.layout == WatermarkLayout::Diagonal {
        style.push_str(";rotation:");
        style.push_str(WATERMARK_DIAGONAL_ROTATION);
    }
    style.push_str(";z-index:");
    style.push_str(WATERMARK_Z_INDEX);
    style.push_str(
        ";mso-position-horizontal:center;mso-position-horizontal-relative:margin\
         ;mso-position-vertical:center;mso-position-vertical-relative:margin",
    );
    style
}

fn write_watermark_run(
    w: &mut Writer<Cursor<Vec<u8>>>,
    shape: &WatermarkShape<'_>,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    w.write_event(Event::Start(start("w:rPr"))).map_err(pkg)?;
    w.write_event(Event::Empty(start("w:noProof")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:rPr")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("w:pict"))).map_err(pkg)?;
    match &shape.watermark.content {
        WatermarkContent::Text(text) => write_watermark_text_shape(w, shape, text)?,
        WatermarkContent::Picture(picture) => {
            write_watermark_picture_shape(w, shape, picture.washout)?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("w:pict")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    Ok(())
}

fn write_watermark_text_shape(
    w: &mut Writer<Cursor<Vec<u8>>>,
    shape: &WatermarkShape<'_>,
    text: &WatermarkText,
) -> Result<(), ExportError> {
    let mut shapetype = start("v:shapetype");
    shapetype.push_attribute(("id", "_x0000_t136"));
    shapetype.push_attribute(("coordsize", "21600,21600"));
    shapetype.push_attribute(("o:spt", "136"));
    shapetype.push_attribute(("adj", "10800"));
    shapetype.push_attribute(("path", "m@7,l@8,m@5,21600l@6,21600e"));
    w.write_event(Event::Start(shapetype)).map_err(pkg)?;
    w.write_event(Event::Start(start("v:formulas")))
        .map_err(pkg)?;
    for eqn in [
        "sum #0 0 10800",
        "prod #0 2 1",
        "sum 21600 0 @1",
        "sum 0 0 @2",
        "sum 21600 0 @3",
        "if @0 @3 0",
        "if @0 21600 @1",
        "if @0 0 @2",
        "if @0 @4 21600",
        "mid @5 @6",
        "mid @8 @5",
        "mid @7 @8",
        "mid @6 @7",
        "sum @6 0 @5",
    ] {
        let mut f = start("v:f");
        f.push_attribute(("eqn", eqn));
        w.write_event(Event::Empty(f)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("v:formulas")))
        .map_err(pkg)?;
    let mut path = start("v:path");
    path.push_attribute(("textpathok", "t"));
    path.push_attribute(("o:connecttype", "custom"));
    path.push_attribute(("o:connectlocs", "@9,0;@10,10800;@11,21600;@12,10800"));
    path.push_attribute(("o:connectangles", "270,180,90,0"));
    w.write_event(Event::Empty(path)).map_err(pkg)?;
    let mut textpath = start("v:textpath");
    textpath.push_attribute(("on", "t"));
    textpath.push_attribute(("fitshape", "t"));
    w.write_event(Event::Empty(textpath)).map_err(pkg)?;
    w.write_event(Event::Start(start("v:handles")))
        .map_err(pkg)?;
    let mut handle = start("v:h");
    handle.push_attribute(("position", "#0,bottomRight"));
    handle.push_attribute(("xrange", "6629,14971"));
    w.write_event(Event::Empty(handle)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("v:handles")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("v:shapetype")))
        .map_err(pkg)?;

    let (width_pt, height_pt) =
        watermark_text_box_pt(text, shape.watermark.layout, shape.page_size);
    let mut el = start("v:shape");
    el.push_attribute(("id", shape.shape_id.as_str()));
    el.push_attribute(("type", "#_x0000_t136"));
    el.push_attribute((
        "style",
        watermark_style(shape, width_pt, height_pt).as_str(),
    ));
    el.push_attribute(("o:allowincell", "f"));
    let fillcolor = format!(
        "#{:02X}{:02X}{:02X}",
        text.color.r, text.color.g, text.color.b
    );
    el.push_attribute(("fillcolor", fillcolor.as_str()));
    el.push_attribute(("stroked", "f"));
    w.write_event(Event::Start(el)).map_err(pkg)?;
    if shape.watermark.semi_transparent {
        let mut fill = start("v:fill");
        fill.push_attribute(("opacity", WATERMARK_FILL_OPACITY));
        w.write_event(Event::Empty(fill)).map_err(pkg)?;
    }
    let mut path = start("v:textpath");
    let mut style = String::from("font-family:\"");
    style.push_str(match &text.font {
        Some(font) => font.name.as_str(),
        None => "Calibri",
    });
    style.push_str("\";font-size:");
    match text.size_half_points {
        Some(half_points) => {
            style.push_str(&format!("{:.1}pt", f64::from(half_points) / 2.0));
        }
        None => style.push_str("1pt"),
    }
    if text.bold {
        style.push_str(";font-weight:bold");
    }
    if text.italic {
        style.push_str(";font-style:italic");
    }
    path.push_attribute(("style", style.as_str()));
    path.push_attribute(("string", strip_xml_forbidden(&text.text).as_ref()));
    w.write_event(Event::Empty(path)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("v:shape")))
        .map_err(pkg)?;
    Ok(())
}

fn write_watermark_picture_shape(
    w: &mut Writer<Cursor<Vec<u8>>>,
    shape: &WatermarkShape<'_>,
    washout: bool,
) -> Result<(), ExportError> {
    let mut shapetype = start("v:shapetype");
    shapetype.push_attribute(("id", "_x0000_t75"));
    shapetype.push_attribute(("coordsize", "21600,21600"));
    shapetype.push_attribute(("o:spt", "75"));
    shapetype.push_attribute(("o:preferrelative", "t"));
    shapetype.push_attribute(("path", "m@4@5l@4@11@9@11@9@5xe"));
    shapetype.push_attribute(("filled", "f"));
    shapetype.push_attribute(("stroked", "f"));
    w.write_event(Event::Start(shapetype)).map_err(pkg)?;
    let mut stroke = start("v:stroke");
    stroke.push_attribute(("joinstyle", "miter"));
    w.write_event(Event::Empty(stroke)).map_err(pkg)?;
    w.write_event(Event::Start(start("v:formulas")))
        .map_err(pkg)?;
    for eqn in [
        "if lineDrawn pixelLineWidth 0",
        "sum @0 1 0",
        "sum 0 0 @1",
        "prod @2 1 2",
        "prod @3 21600 pixelWidth",
        "prod @3 21600 pixelHeight",
        "sum @0 0 1",
        "prod @6 1 2",
        "prod @7 21600 pixelWidth",
        "sum @8 21600 0",
        "prod @7 21600 pixelHeight",
        "sum @10 21600 0",
    ] {
        let mut f = start("v:f");
        f.push_attribute(("eqn", eqn));
        w.write_event(Event::Empty(f)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("v:formulas")))
        .map_err(pkg)?;
    let mut path = start("v:path");
    path.push_attribute(("o:extrusionok", "f"));
    path.push_attribute(("gradientshapeok", "t"));
    path.push_attribute(("o:connecttype", "rect"));
    w.write_event(Event::Empty(path)).map_err(pkg)?;
    let mut lock = start("o:lock");
    lock.push_attribute(("v:ext", "edit"));
    lock.push_attribute(("aspectratio", "t"));
    w.write_event(Event::Empty(lock)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("v:shapetype")))
        .map_err(pkg)?;

    let WatermarkContent::Picture(picture) = &shape.watermark.content else {
        return Ok(());
    };
    let side_pt = watermark_picture_side_pt(picture.scale_percent, shape.page_size);
    let mut el = start("v:shape");
    el.push_attribute(("id", shape.shape_id.as_str()));
    el.push_attribute(("type", "#_x0000_t75"));
    el.push_attribute(("style", watermark_style(shape, side_pt, side_pt).as_str()));
    el.push_attribute(("o:allowincell", "f"));
    w.write_event(Event::Start(el)).map_err(pkg)?;
    let mut imagedata = start("v:imagedata");
    if let Some(rel_id) = &shape.image_rel_id {
        imagedata.push_attribute(("r:id", rel_id.as_str()));
    }
    imagedata.push_attribute(("o:title", ""));
    if washout {
        imagedata.push_attribute(("gain", WATERMARK_WASHOUT_GAIN));
        imagedata.push_attribute(("blacklevel", WATERMARK_WASHOUT_BLACKLEVEL));
    }
    w.write_event(Event::Empty(imagedata)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("v:shape")))
        .map_err(pkg)?;
    Ok(())
}

fn font_table_xml(
    fonts: &[FontDescriptor],
    programs: &[ProgramEmbed],
    media: &BTreeMap<String, Vec<u8>>,
    reporter: &mut Reporter,
) -> Result<(Vec<u8>, Vec<RelEntry>), ExportError> {
    let mut w = new_writer();
    let mut font_rels: Vec<RelEntry> = Vec::new();
    let mut root = start("w:fonts");
    root.push_attribute(("xmlns:w", W_NS));
    root.push_attribute(("xmlns:r", R_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for font in fonts {
        let mut el = start("w:font");
        el.push_attribute(("w:name", font.name.as_str()));
        w.write_event(Event::Start(el)).map_err(pkg)?;
        for (value, name) in [
            (&font.alt_name, "w:altName"),
            (&font.panose1, "w:panose1"),
            (&font.charset, "w:charset"),
        ] {
            if let Some(value) = value {
                let mut child = start(name);
                child.push_attribute(("w:val", value.as_str()));
                w.write_event(Event::Empty(child)).map_err(pkg)?;
            }
        }
        if let Some(family) = font.family {
            let mut child = start("w:family");
            child.push_attribute(("w:val", font_family_token(family)));
            w.write_event(Event::Empty(child)).map_err(pkg)?;
        }
        if let Some(pitch) = font.pitch {
            let mut child = start("w:pitch");
            child.push_attribute(("w:val", font_pitch_token(pitch)));
            w.write_event(Event::Empty(child)).map_err(pkg)?;
        }
        if !font.sig.is_empty() {
            let mut child = start("w:sig");
            for (value, name) in [
                (&font.sig.usb0, "w:usb0"),
                (&font.sig.usb1, "w:usb1"),
                (&font.sig.usb2, "w:usb2"),
                (&font.sig.usb3, "w:usb3"),
                (&font.sig.csb0, "w:csb0"),
                (&font.sig.csb1, "w:csb1"),
            ] {
                if let Some(value) = value {
                    child.push_attribute((name, value.as_str()));
                }
            }
            w.write_event(Event::Empty(child)).map_err(pkg)?;
        }
        if font.not_true_type {
            w.write_event(Event::Empty(start("w:notTrueType")))
                .map_err(pkg)?;
        }
        let mut embeds: Vec<(&'static str, &str, &str, bool, &str)> = Vec::new();
        for (name, face) in font.embedded.faces() {
            if !is_writable_part_name(&face.part_name, true) {
                reporter.record_part(
                    "docx.export.embedded_font.invalid_part_name",
                    &face.part_name,
                    Disposition::OmittedNotRetained,
                );
                continue;
            }
            if !media.contains_key(&face.part_name) {
                reporter.record_part(
                    "docx.export.embedded_font.missing_bytes",
                    &face.part_name,
                    Disposition::OmittedNotRetained,
                );
                continue;
            }
            embeds.push((
                name,
                face.relationship_id.as_str(),
                face.font_key.as_str(),
                face.subsetted,
                face.part_name.as_str(),
            ));
        }
        for program in programs
            .iter()
            .filter(|program| program.family == font.name)
        {
            embeds.push(program_embed(program));
        }
        write_embeds(&mut w, &mut embeds, &mut font_rels)?;
        w.write_event(Event::End(BytesEnd::new("w:font")))
            .map_err(pkg)?;
    }
    let mut made: Vec<&str> = Vec::new();
    for program in programs {
        let family = program.family.as_str();
        if made.contains(&family) || fonts.iter().any(|font| font.name == family) {
            continue;
        }
        made.push(family);
        let mut el = start("w:font");
        el.push_attribute(("w:name", family));
        w.write_event(Event::Start(el)).map_err(pkg)?;
        let mut embeds: Vec<_> = programs
            .iter()
            .filter(|program| program.family == family)
            .map(program_embed)
            .collect();
        write_embeds(&mut w, &mut embeds, &mut font_rels)?;
        w.write_event(Event::End(BytesEnd::new("w:font")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:fonts")))
        .map_err(pkg)?;
    Ok((finish(w), font_rels))
}

type EmbedEntry<'a> = (&'static str, &'a str, &'a str, bool, &'a str);

fn program_embed(program: &ProgramEmbed) -> EmbedEntry<'_> {
    (
        program.style.embed_element(),
        program.relationship_id.as_str(),
        program.font_key.as_str(),
        program.subsetted,
        program.part_name.as_str(),
    )
}

fn write_embeds(
    w: &mut Writer<Cursor<Vec<u8>>>,
    embeds: &mut [EmbedEntry<'_>],
    font_rels: &mut Vec<RelEntry>,
) -> Result<(), ExportError> {
    const ORDER: [&str; 4] = [
        "w:embedRegular",
        "w:embedBold",
        "w:embedItalic",
        "w:embedBoldItalic",
    ];
    embeds.sort_by_key(|(name, ..)| ORDER.iter().position(|slot| slot == name));
    for (name, relationship_id, font_key, subsetted, part_name) in embeds.iter() {
        let mut child = start(name);
        child.push_attribute(("r:id", *relationship_id));
        child.push_attribute(("w:fontKey", *font_key));
        if *subsetted {
            child.push_attribute(("w:subsetted", "true"));
        }
        w.write_event(Event::Empty(child)).map_err(pkg)?;
        font_rels.push((
            (*relationship_id).to_owned(),
            word_relative_target(part_name),
        ));
    }
    Ok(())
}

fn attached_template_rels_xml(target: &str) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut root = start("Relationships");
    root.push_attribute(("xmlns", REL_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    let mut rel = start("Relationship");
    rel.push_attribute(("Id", ATTACHED_TEMPLATE_REL_ID));
    rel.push_attribute(("Type", ATTACHED_TEMPLATE_REL_TYPE));
    rel.push_attribute(("Target", target));
    rel.push_attribute(("TargetMode", "External"));
    w.write_event(Event::Empty(rel)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("Relationships")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn font_rels_xml(rels: &[RelEntry]) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut root = start("Relationships");
    root.push_attribute(("xmlns", REL_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for (id, target) in rels {
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", id.as_str()));
        rel.push_attribute(("Type", FONT_REL_TYPE));
        rel.push_attribute(("Target", target.as_str()));
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("Relationships")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn font_family_token(family: FontFamilyKind) -> &'static str {
    match family {
        FontFamilyKind::Auto => "auto",
        FontFamilyKind::Decorative => "decorative",
        FontFamilyKind::Modern => "modern",
        FontFamilyKind::Roman => "roman",
        FontFamilyKind::Script => "script",
        FontFamilyKind::Swiss => "swiss",
    }
}

fn font_pitch_token(pitch: FontPitch) -> &'static str {
    match pitch {
        FontPitch::Default => "default",
        FontPitch::Fixed => "fixed",
        FontPitch::Variable => "variable",
    }
}

fn theme_xml(
    font_scheme: Option<&FontScheme>,
    color_scheme: Option<&ColorScheme>,
    format_scheme_xml: Option<&str>,
) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut root = start("a:theme");
    root.push_attribute(("xmlns:a", A_NS));
    root.push_attribute(("name", "Office Theme"));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    w.write_event(Event::Start(start("a:themeElements")))
        .map_err(pkg)?;
    if let Some(scheme) = color_scheme {
        write_color_scheme(&mut w, scheme)?;
    }
    if let Some(scheme) = font_scheme {
        let mut font_scheme = start("a:fontScheme");
        font_scheme.push_attribute(("name", "Office"));
        w.write_event(Event::Start(font_scheme)).map_err(pkg)?;
        write_font_collection(&mut w, "a:majorFont", &scheme.major)?;
        write_font_collection(&mut w, "a:minorFont", &scheme.minor)?;
        w.write_event(Event::End(BytesEnd::new("a:fontScheme")))
            .map_err(pkg)?;
    }
    if let Some(xml) = format_scheme_xml {
        w.get_mut().write_all(xml.as_bytes()).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("a:themeElements")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:theme")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn write_color_scheme(
    w: &mut Writer<Cursor<Vec<u8>>>,
    scheme: &ColorScheme,
) -> Result<(), ExportError> {
    let mut root = start("a:clrScheme");
    root.push_attribute(("name", scheme.name.as_str()));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for (tag, color) in [
        ("a:dk1", &scheme.dark1),
        ("a:lt1", &scheme.light1),
        ("a:dk2", &scheme.dark2),
        ("a:lt2", &scheme.light2),
        ("a:accent1", &scheme.accent1),
        ("a:accent2", &scheme.accent2),
        ("a:accent3", &scheme.accent3),
        ("a:accent4", &scheme.accent4),
        ("a:accent5", &scheme.accent5),
        ("a:accent6", &scheme.accent6),
        ("a:hlink", &scheme.hyperlink),
        ("a:folHlink", &scheme.followed_hyperlink),
    ] {
        w.write_event(Event::Start(start(tag))).map_err(pkg)?;
        write_scheme_color(w, color)?;
        w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("a:clrScheme")))
        .map_err(pkg)?;
    Ok(())
}

fn write_scheme_color(
    w: &mut Writer<Cursor<Vec<u8>>>,
    color: &SchemeColor,
) -> Result<(), ExportError> {
    match color {
        SchemeColor::Srgb(rgb) => {
            let mut el = start("a:srgbClr");
            el.push_attribute(("val", rgb_hex(rgb).as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        SchemeColor::System(system) => {
            let mut el = start("a:sysClr");
            el.push_attribute(("val", system.value.as_str()));
            if let Some(last) = &system.last_color {
                el.push_attribute(("lastClr", rgb_hex(last).as_str()));
            }
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
    }
    Ok(())
}

fn write_font_collection(
    w: &mut Writer<Cursor<Vec<u8>>>,
    tag: &str,
    collection: &FontCollection,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start(tag))).map_err(pkg)?;
    for (entry_tag, entry) in [
        ("a:latin", &collection.latin),
        ("a:ea", &collection.ea),
        ("a:cs", &collection.cs),
    ] {
        let mut el = start(entry_tag);
        el.push_attribute(("typeface", entry.typeface.as_str()));
        if let Some(value) = &entry.panose {
            el.push_attribute(("panose", value.as_str()));
        }
        if let Some(value) = &entry.pitch_family {
            el.push_attribute(("pitchFamily", value.as_str()));
        }
        if let Some(value) = &entry.charset {
            el.push_attribute(("charset", value.as_str()));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    for over in &collection.script_overrides {
        let mut el = start("a:font");
        el.push_attribute(("script", over.script.as_str()));
        el.push_attribute(("typeface", over.typeface.as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
    Ok(())
}

fn styles_xml(
    styles: &DefinitionMap<StyleId, Style>,
    document_defaults: Option<&DocumentDefaults>,
    latent_styles: Option<&LatentStyles>,
    tokens: &IdTokens,
) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut root = start("w:styles");
    root.push_attribute(("xmlns:w", W_NS));
    declare_fold_namespaces(&mut root);
    w.write_event(Event::Start(root)).map_err(pkg)?;
    if let Some(defaults) = document_defaults {
        w.write_event(Event::Start(start("w:docDefaults")))
            .map_err(pkg)?;
        w.write_event(Event::Start(start("w:rPrDefault")))
            .map_err(pkg)?;
        if let Some(run) = &defaults.run {
            if *run == RunProperties::default() {
                w.write_event(Event::Empty(start("w:rPr"))).map_err(pkg)?;
            } else {
                write_run_properties(&mut w, run)?;
            }
        }
        w.write_event(Event::End(BytesEnd::new("w:rPrDefault")))
            .map_err(pkg)?;
        w.write_event(Event::Start(start("w:pPrDefault")))
            .map_err(pkg)?;
        if let Some(paragraph) = &defaults.paragraph {
            if *paragraph == ParagraphProperties::default() {
                w.write_event(Event::Empty(start("w:pPr"))).map_err(pkg)?;
            } else {
                write_paragraph_properties(&mut w, paragraph, None, tokens)?;
            }
        }
        w.write_event(Event::End(BytesEnd::new("w:pPrDefault")))
            .map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("w:docDefaults")))
            .map_err(pkg)?;
    }
    if let Some(latent) = latent_styles {
        let mut el = start("w:latentStyles");
        for (name, value) in [
            ("w:defLockedState", latent.default_locked_state),
            ("w:defSemiHidden", latent.default_semi_hidden),
            ("w:defUnhideWhenUsed", latent.default_unhide_when_used),
            ("w:defQFormat", latent.default_q_format),
        ] {
            if let Some(value) = value {
                el.push_attribute((name, if value { "1" } else { "0" }));
            }
        }
        if let Some(priority) = latent.default_ui_priority {
            el.push_attribute(("w:defUIPriority", priority.to_string().as_str()));
        }
        if let Some(count) = latent.count {
            el.push_attribute(("w:count", count.to_string().as_str()));
        }
        if latent.exceptions.is_empty() {
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        } else {
            w.write_event(Event::Start(el)).map_err(pkg)?;
            for exception in &latent.exceptions {
                let mut el = start("w:lsdException");
                el.push_attribute(("w:name", exception.name.as_str()));
                for (name, value) in [
                    ("w:locked", exception.locked),
                    ("w:semiHidden", exception.semi_hidden),
                    ("w:unhideWhenUsed", exception.unhide_when_used),
                    ("w:qFormat", exception.q_format),
                ] {
                    if let Some(value) = value {
                        el.push_attribute((name, if value { "1" } else { "0" }));
                    }
                }
                if let Some(priority) = exception.ui_priority {
                    el.push_attribute(("w:uiPriority", priority.to_string().as_str()));
                }
                w.write_event(Event::Empty(el)).map_err(pkg)?;
            }
            w.write_event(Event::End(BytesEnd::new("w:latentStyles")))
                .map_err(pkg)?;
        }
    }
    for (id, style) in styles.iter() {
        let style_id = style_id_token(*id);
        let mut el = start("w:style");
        el.push_attribute(("w:type", style_kind_token(style.kind)));
        el.push_attribute(("w:styleId", style_id.as_str()));
        if style.is_default {
            el.push_attribute(("w:default", "1"));
        }
        if style.custom_style {
            el.push_attribute(("w:customStyle", "1"));
        }
        w.write_event(Event::Start(el)).map_err(pkg)?;
        if let Some(name) = &style.name {
            let mut el = start("w:name");
            el.push_attribute(("w:val", name.as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        if let Some(aliases) = &style.aliases {
            let mut el = start("w:aliases");
            el.push_attribute(("w:val", aliases.as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        for (element, reference) in [
            ("w:basedOn", style.based_on),
            ("w:next", style.next),
            ("w:link", style.link),
        ] {
            if let Some(reference) = reference {
                let mut el = start(element);
                el.push_attribute(("w:val", style_id_token(reference).as_str()));
                w.write_event(Event::Empty(el)).map_err(pkg)?;
            }
        }
        if style.hidden {
            w.write_event(Event::Empty(start("w:hidden")))
                .map_err(pkg)?;
        }
        if let Some(priority) = style.ui_priority {
            let mut el = start("w:uiPriority");
            el.push_attribute(("w:val", priority.to_string().as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        for (on, element) in [
            (style.semi_hidden, "w:semiHidden"),
            (style.unhide_when_used, "w:unhideWhenUsed"),
            (style.q_format, "w:qFormat"),
            (style.locked, "w:locked"),
        ] {
            if on {
                w.write_event(Event::Empty(start(element))).map_err(pkg)?;
            }
        }
        write_style_properties(
            &mut w,
            tokens,
            &style.paragraph,
            &style.run,
            &style.table,
            &style.table_row,
            &style.table_cell,
        )?;
        for over in &style.conditional {
            write_conditional_format(tokens, &mut w, over)?;
        }
        w.write_event(Event::End(BytesEnd::new("w:style")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:styles")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn style_kind_token(kind: StyleKind) -> &'static str {
    match kind {
        StyleKind::Paragraph => "paragraph",
        StyleKind::Character => "character",
        StyleKind::Table => "table",
        StyleKind::Numbering => "numbering",
    }
}

fn write_style_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    tokens: &IdTokens,
    paragraph: &Option<ParagraphProperties>,
    run: &Option<RunProperties>,
    table: &Option<TableProperties>,
    table_row: &Option<TableRowProperties>,
    table_cell: &Option<TableCellProperties>,
) -> Result<(), ExportError> {
    if let Some(paragraph) = paragraph {
        if *paragraph == ParagraphProperties::default() {
            w.write_event(Event::Empty(start("w:pPr"))).map_err(pkg)?;
        } else {
            write_paragraph_properties(w, paragraph, None, tokens)?;
        }
    }
    if let Some(run) = run {
        if *run == RunProperties::default() {
            w.write_event(Event::Empty(start("w:rPr"))).map_err(pkg)?;
        } else {
            write_run_properties(w, run)?;
        }
    }
    if let Some(table) = table {
        if *table == TableProperties::default() {
            w.write_event(Event::Empty(start("w:tblPr"))).map_err(pkg)?;
        } else {
            write_table_properties(w, table)?;
        }
    }
    if let Some(row) = table_row {
        if *row == TableRowProperties::default() {
            w.write_event(Event::Empty(start("w:trPr"))).map_err(pkg)?;
        } else {
            write_row_properties(w, row)?;
        }
    }
    if let Some(cell) = table_cell {
        if *cell == TableCellProperties::default() {
            w.write_event(Event::Empty(start("w:tcPr"))).map_err(pkg)?;
        } else {
            write_cell_properties(w, cell)?;
        }
    }
    Ok(())
}

fn write_conditional_format(
    tokens: &IdTokens,
    w: &mut Writer<Cursor<Vec<u8>>>,
    over: &TableStyleOverride,
) -> Result<(), ExportError> {
    let mut el = start("w:tblStylePr");
    el.push_attribute(("w:type", table_style_region_token(over.region)));
    w.write_event(Event::Start(el)).map_err(pkg)?;
    write_style_properties(
        w,
        tokens,
        &over.paragraph,
        &over.run,
        &over.table,
        &over.table_row,
        &over.table_cell,
    )?;
    w.write_event(Event::End(BytesEnd::new("w:tblStylePr")))
        .map_err(pkg)?;
    Ok(())
}

fn table_style_region_token(region: TableStyleRegion) -> &'static str {
    match region {
        TableStyleRegion::WholeTable => "wholeTable",
        TableStyleRegion::FirstRow => "firstRow",
        TableStyleRegion::LastRow => "lastRow",
        TableStyleRegion::FirstColumn => "firstCol",
        TableStyleRegion::LastColumn => "lastCol",
        TableStyleRegion::Band1Horizontal => "band1Horz",
        TableStyleRegion::Band2Horizontal => "band2Horz",
        TableStyleRegion::Band1Vertical => "band1Vert",
        TableStyleRegion::Band2Vertical => "band2Vert",
        TableStyleRegion::NorthEastCell => "neCell",
        TableStyleRegion::NorthWestCell => "nwCell",
        TableStyleRegion::SouthEastCell => "seCell",
        TableStyleRegion::SouthWestCell => "swCell",
    }
}

fn push_password(el: &mut BytesStart<'_>, password: Option<&PasswordVerifier>) {
    for (attribute, value) in password
        .map(|p| p.attributes.as_slice())
        .unwrap_or_default()
    {
        el.push_attribute((
            format!("w:{}", attribute.local_name()).as_str(),
            value.as_str(),
        ));
    }
}

fn settings_xml(
    settings: &DocumentSettings,
    reporter: &mut Reporter,
) -> Result<Vec<u8>, ExportError> {
    let math_properties = settings
        .math_properties_xml
        .as_deref()
        .filter(|xml| settings_fragment_is_writable(xml, "mathPr", reporter));
    let shape_defaults = settings
        .shape_defaults_xml
        .as_deref()
        .filter(|xml| settings_fragment_is_writable(xml, "shapeDefaults", reporter));
    let header_shape_defaults = settings
        .header_shape_defaults_xml
        .as_deref()
        .filter(|xml| settings_fragment_is_writable(xml, "hdrShapeDefaults", reporter));
    let w14 = settings.document_id_w14.is_some() || settings.default_image_dpi.is_some();
    let w15 = settings.document_id_w15.is_some();
    let mut w = new_writer();
    let mut root = start("w:settings");
    root.push_attribute(("xmlns:w", W_NS));
    if math_properties.is_some() {
        root.push_attribute(("xmlns:m", M_NS));
    }
    if settings.attached_template.is_some() {
        root.push_attribute(("xmlns:r", R_NS));
    }
    if shape_defaults.is_some() || header_shape_defaults.is_some() {
        root.push_attribute(("xmlns:o", O_NS));
        root.push_attribute(("xmlns:v", V_NS));
    }
    if w14 || w15 {
        root.push_attribute(("xmlns:mc", MC_NS));
        if w14 {
            root.push_attribute(("xmlns:w14", W14_NS));
        }
        if w15 {
            root.push_attribute(("xmlns:w15", W15_NS));
        }
        let ignorable = match (w14, w15) {
            (true, true) => "w14 w15",
            (true, false) => "w14",
            _ => "w15",
        };
        root.push_attribute(("mc:Ignorable", ignorable));
    }
    w.write_event(Event::Start(root)).map_err(pkg)?;
    if let Some(protection) = &settings.write_protection {
        let mut el = start("w:writeProtection");
        if protection.recommended {
            el.push_attribute(("w:recommended", "1"));
        }
        push_password(&mut el, protection.password.as_ref());
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(view) = settings.view {
        let mut el = start("w:view");
        el.push_attribute(("w:val", document_view_token(view)));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    write_zoom(&mut w, &settings.zoom)?;
    if settings.display_background_shape {
        w.write_event(Event::Empty(start("w:displayBackgroundShape")))
            .map_err(pkg)?;
    }
    for (name, on) in [
        ("w:embedTrueTypeFonts", settings.embed_true_type_fonts),
        ("w:embedSystemFonts", settings.embed_system_fonts),
        ("w:saveSubsetFonts", settings.save_subset_fonts),
    ] {
        if on {
            w.write_event(Event::Empty(start(name))).map_err(pkg)?;
        }
    }
    if settings.mirror_margins {
        w.write_event(Event::Empty(start("w:mirrorMargins")))
            .map_err(pkg)?;
    }
    if !settings.proof_state.is_empty() {
        let mut el = start("w:proofState");
        if let Some(state) = settings.proof_state.spelling {
            el.push_attribute(("w:spelling", proof_state_token(state)));
        }
        if let Some(state) = settings.proof_state.grammar {
            el.push_attribute(("w:grammar", proof_state_token(state)));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if settings.attached_template.is_some() {
        let mut el = start("w:attachedTemplate");
        el.push_attribute(("r:id", ATTACHED_TEMPLATE_REL_ID));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if settings.track_changes {
        w.write_event(Event::Empty(start("w:trackRevisions")))
            .map_err(pkg)?;
    }
    if let Some(protection) = &settings.document_protection {
        let mut el = start("w:documentProtection");
        el.push_attribute(("w:edit", protection_edit_token(protection.edit)));
        el.push_attribute((
            "w:enforcement",
            if protection.enforcement { "1" } else { "0" },
        ));
        if protection.formatting {
            el.push_attribute(("w:formatting", "1"));
        }
        push_password(&mut el, protection.password.as_ref());
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(value) = settings.default_tab_stop {
        let mut el = start("w:defaultTabStop");
        el.push_attribute(("w:val", value.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if settings.auto_hyphenation {
        w.write_event(Event::Empty(start("w:autoHyphenation")))
            .map_err(pkg)?;
    }
    if let Some(value) = settings.consecutive_hyphen_limit {
        let mut el = start("w:consecutiveHyphenLimit");
        el.push_attribute(("w:val", value.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(value) = settings.hyphenation_zone {
        let mut el = start("w:hyphenationZone");
        el.push_attribute(("w:val", value.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if settings.do_not_hyphenate_caps {
        w.write_event(Event::Empty(start("w:doNotHyphenateCaps")))
            .map_err(pkg)?;
    }
    if let Some(style) = &settings.default_table_style {
        let mut el = start("w:defaultTableStyle");
        el.push_attribute(("w:val", style.as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if settings.even_and_odd_headers {
        w.write_event(Event::Empty(start("w:evenAndOddHeaders")))
            .map_err(pkg)?;
    }
    let grid = &settings.drawing_grid;
    for (name, value) in [
        ("w:drawingGridHorizontalSpacing", grid.horizontal_spacing),
        ("w:drawingGridVerticalSpacing", grid.vertical_spacing),
        (
            "w:displayHorizontalDrawingGridEvery",
            grid.display_horizontal_every,
        ),
        (
            "w:displayVerticalDrawingGridEvery",
            grid.display_vertical_every,
        ),
    ] {
        if let Some(value) = value {
            let mut el = start(name);
            el.push_attribute(("w:val", value.to_string().as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
    }
    if grid.do_not_use_margins_for_origin {
        w.write_event(Event::Empty(start("w:doNotUseMarginsForDrawingGridOrigin")))
            .map_err(pkg)?;
    }
    for (name, value) in [
        ("w:drawingGridHorizontalOrigin", grid.horizontal_origin),
        ("w:drawingGridVerticalOrigin", grid.vertical_origin),
    ] {
        if let Some(value) = value {
            let mut el = start(name);
            el.push_attribute(("w:val", value.to_string().as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
    }
    if settings.save_preview_picture {
        w.write_event(Event::Empty(start("w:savePreviewPicture")))
            .map_err(pkg)?;
    }
    if settings.update_fields {
        w.write_event(Event::Empty(start("w:updateFields")))
            .map_err(pkg)?;
    }
    if let Some(xml) = header_shape_defaults {
        w.get_mut().write_all(xml.as_bytes()).map_err(pkg)?;
    }
    write_section_note_props(&mut w, "w:footnotePr", &settings.footnote_props)?;
    write_section_note_props(&mut w, "w:endnotePr", &settings.endnote_props)?;
    if settings.adjust_line_height_in_table
        || settings.use_fe_layout
        || !settings.compat.is_empty()
        || !settings.compat_options.is_empty()
    {
        w.write_event(Event::Start(start("w:compat")))
            .map_err(pkg)?;
        for name in LEGACY_COMPAT_OPTIONS {
            let on = match name {
                "adjustLineHeightInTable" => settings.adjust_line_height_in_table,
                "useFELayout" => settings.use_fe_layout,
                _ => settings.compat_options.iter().any(|held| held == name),
            };
            if on {
                w.write_event(Event::Empty(start(&format!("w:{name}"))))
                    .map_err(pkg)?;
            }
        }
        for setting in &settings.compat {
            let mut el = start("w:compatSetting");
            el.push_attribute(("w:name", setting.name.as_str()));
            el.push_attribute(("w:uri", setting.uri.as_str()));
            el.push_attribute(("w:val", setting.val.as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new("w:compat")))
            .map_err(pkg)?;
    }
    if let Some(xml) = math_properties {
        w.get_mut().write_all(xml.as_bytes()).map_err(pkg)?;
    }
    let languages = &settings.theme_font_languages;
    if !languages.is_empty() {
        let mut el = start("w:themeFontLang");
        for (value, attribute) in [
            (&languages.latin, "w:val"),
            (&languages.east_asia, "w:eastAsia"),
            (&languages.bidi, "w:bidi"),
        ] {
            if let Some(value) = value {
                el.push_attribute((attribute, value.as_str()));
            }
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if settings.do_not_auto_compress_pictures {
        w.write_event(Event::Empty(start("w:doNotAutoCompressPictures")))
            .map_err(pkg)?;
    }
    if let Some(xml) = shape_defaults {
        w.get_mut().write_all(xml.as_bytes()).map_err(pkg)?;
    }
    for (name, value) in [
        ("w:decimalSymbol", &settings.decimal_symbol),
        ("w:listSeparator", &settings.list_separator),
    ] {
        if let Some(value) = value {
            let mut el = start(name);
            el.push_attribute(("w:val", value.as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
    }
    if let Some(id) = &settings.document_id_w14 {
        let mut el = start("w14:docId");
        el.push_attribute(("w14:val", id.as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(dpi) = settings.default_image_dpi {
        let mut el = start("w14:defaultImageDpi");
        el.push_attribute(("w14:val", dpi.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(id) = &settings.document_id_w15 {
        let mut el = start("w15:docId");
        el.push_attribute(("w15:val", id.as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:settings")))
        .map_err(pkg)?;
    Ok(finish(w))
}

const SETTINGS_FRAGMENT_NAMESPACES: [(&[u8], &str); 4] =
    [(b"w", W_NS), (b"m", M_NS), (b"o", O_NS), (b"v", V_NS)];

fn settings_fragment_is_writable(xml: &str, local: &'static str, reporter: &mut Reporter) -> bool {
    let writable = settings_fragment_is_well_formed(xml, local.as_bytes());
    if !writable {
        reporter.record_construct(
            "docx.export.settings.fragment_refused",
            "word/settings.xml",
            local,
            None,
            Disposition::OmittedNotRetained,
        );
    }
    writable
}

fn settings_fragment_is_well_formed(xml: &str, local: &[u8]) -> bool {
    let resolves = |prefix: &[u8]| {
        SETTINGS_FRAGMENT_NAMESPACES
            .iter()
            .any(|(allowed, _)| *allowed == prefix)
    };
    let names_resolve = |element: &BytesStart<'_>| {
        element
            .name()
            .prefix()
            .is_some_and(|p| resolves(p.as_ref()))
            && element.attributes().all(|attribute| {
                let Ok(attribute) = attribute else {
                    return false;
                };
                let key = attribute.key.as_ref();
                if key == b"xmlns" {
                    return false;
                }
                if let Some(prefix) = key.strip_prefix(b"xmlns:") {
                    return SETTINGS_FRAGMENT_NAMESPACES.iter().any(|(allowed, uri)| {
                        *allowed == prefix && attribute.value.as_ref() == uri.as_bytes()
                    });
                }
                attribute.key.prefix().is_none_or(|p| resolves(p.as_ref()))
            })
    };
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut depth = 0_u32;
    let mut closed = false;
    loop {
        let Ok(event) = reader.read_event() else {
            return false;
        };
        match event {
            Event::Eof => return closed,
            _ if closed => return false,
            Event::Start(element) | Event::Empty(element)
                if depth == 0 && element.local_name().as_ref() != local =>
            {
                return false;
            }
            Event::Start(element) => {
                if !names_resolve(&element) {
                    return false;
                }
                depth += 1;
            }
            Event::Empty(element) => {
                if !names_resolve(&element) {
                    return false;
                }
                closed = depth == 0;
            }
            Event::End(_) => {
                let Some(open) = depth.checked_sub(1) else {
                    return false;
                };
                depth = open;
                closed = depth == 0;
            }
            Event::Text(_) | Event::GeneralRef(_) | Event::CData(_) | Event::Comment(_)
                if depth > 0 => {}
            _ => return false,
        }
    }
}

const fn document_view_token(view: DocumentView) -> &'static str {
    match view {
        DocumentView::None => "none",
        DocumentView::Print => "print",
        DocumentView::Outline => "outline",
        DocumentView::MasterPages => "masterPages",
        DocumentView::Normal => "normal",
        DocumentView::Web => "web",
    }
}

fn write_zoom(w: &mut Writer<Cursor<Vec<u8>>>, zoom: &Zoom) -> Result<(), ExportError> {
    if zoom.is_empty() {
        return Ok(());
    }
    let mut el = start("w:zoom");
    if let Some(mode) = zoom.mode {
        el.push_attribute(("w:val", zoom_mode_token(mode)));
    }
    let percent = zoom.percent.map(|value| value.to_string());
    if let Some(percent) = &percent {
        el.push_attribute(("w:percent", percent.as_str()));
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn proof_state_token(state: ProofState) -> &'static str {
    match state {
        ProofState::Clean => "clean",
        ProofState::Dirty => "dirty",
    }
}

fn protection_edit_token(edit: DocumentProtectionEdit) -> &'static str {
    match edit {
        DocumentProtectionEdit::None => "none",
        DocumentProtectionEdit::ReadOnly => "readOnly",
        DocumentProtectionEdit::Comments => "comments",
        DocumentProtectionEdit::TrackedChanges => "trackedChanges",
        DocumentProtectionEdit::Forms => "forms",
    }
}

fn zoom_mode_token(mode: ZoomMode) -> &'static str {
    match mode {
        ZoomMode::None => "none",
        ZoomMode::FullPage => "fullPage",
        ZoomMode::BestFit => "bestFit",
        ZoomMode::TextFit => "textFit",
    }
}

fn style_id_token(id: StyleId) -> String {
    id.node_id().as_u128().to_string()
}

fn numbering_xml(
    abstracts: &DefinitionMap<AbstractNumberingId, AbstractNumbering>,
    instances: &DefinitionMap<NumberingInstanceId, NumberingInstance>,
    tokens: &IdTokens,
    media: &DefinitionMap<MediaId, MediaReference>,
) -> Result<(Vec<u8>, Vec<MediaRel>), ExportError> {
    let mut pictures = BTreeMap::new();
    for level in abstracts.iter().flat_map(|(_, a)| &a.levels).chain(
        instances
            .iter()
            .flat_map(|(_, n)| &n.overrides)
            .filter_map(|o| o.definition.as_ref()),
    ) {
        if let Some(picture) = level.picture_bullet
            && media.contains_key(&picture.media)
        {
            pictures.insert((picture.media, picture.width, picture.height), 0_u32);
        }
    }
    for (index, id) in pictures.values_mut().enumerate() {
        *id = index as u32;
    }
    let mut own_media = Vec::new();
    let mut w = new_writer();
    let mut root = start("w:numbering");
    root.push_attribute(("xmlns:w", W_NS));
    root.push_attribute(("xmlns:r", R_NS));
    root.push_attribute(("xmlns:v", "urn:schemas-microsoft-com:vml"));
    declare_fold_namespaces(&mut root);
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for ((media_id, width, height), id) in &pictures {
        let reference = media
            .get(media_id)
            .expect("picture map contains only available media");
        let relationship = format!("rIdPictureBullet{id}");
        own_media.push((
            relationship.clone(),
            word_relative_target(&reference.part_name),
        ));
        let mut bullet = start("w:numPicBullet");
        bullet.push_attribute(("w:numPicBulletId", id.to_string().as_str()));
        w.write_event(Event::Start(bullet)).map_err(pkg)?;
        w.write_event(Event::Start(start("w:pict"))).map_err(pkg)?;
        let mut shape = start("v:shape");
        shape.push_attribute(("id", format!("_x0000_i{}", 1025 + id).as_str()));
        shape.push_attribute(("type", "#_x0000_t75"));
        shape.push_attribute((
            "style",
            format!(
                "width:{:.2}pt;height:{:.2}pt",
                f64::from(*width) / 20.0,
                f64::from(*height) / 20.0
            )
            .as_str(),
        ));
        w.write_event(Event::Start(shape)).map_err(pkg)?;
        let mut image = start("v:imagedata");
        image.push_attribute(("r:id", relationship.as_str()));
        w.write_event(Event::Empty(image)).map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("v:shape")))
            .map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("w:pict")))
            .map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("w:numPicBullet")))
            .map_err(pkg)?;
    }
    for (id, abstract_num) in abstracts.iter() {
        let mut el = start("w:abstractNum");
        el.push_attribute(("w:abstractNumId", tokens.abstract_numbering(*id).as_str()));
        w.write_event(Event::Start(el)).map_err(pkg)?;
        if let Some(kind) = abstract_num.multi_level_type {
            use crate::docs::model::v1::MultiLevelType;
            let mut mlt = start("w:multiLevelType");
            mlt.push_attribute((
                "w:val",
                match kind {
                    MultiLevelType::SingleLevel => "singleLevel",
                    MultiLevelType::Multilevel => "multilevel",
                    MultiLevelType::HybridMultilevel => "hybridMultilevel",
                },
            ));
            w.write_event(Event::Empty(mlt)).map_err(pkg)?;
        }
        if let Some(style_link) = abstract_num.style_link {
            let mut el = start("w:styleLink");
            el.push_attribute(("w:val", style_id_token(style_link).as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        if let Some(num_style_link) = abstract_num.num_style_link {
            let mut el = start("w:numStyleLink");
            el.push_attribute(("w:val", style_id_token(num_style_link).as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        for level in &abstract_num.levels {
            write_level(&mut w, level, tokens, &pictures)?;
        }
        w.write_event(Event::End(BytesEnd::new("w:abstractNum")))
            .map_err(pkg)?;
    }
    for (id, instance) in instances.iter() {
        let mut el = start("w:num");
        el.push_attribute(("w:numId", tokens.numbering(*id).as_str()));
        w.write_event(Event::Start(el)).map_err(pkg)?;
        let mut a = start("w:abstractNumId");
        a.push_attribute((
            "w:val",
            tokens.abstract_numbering(instance.abstract_ref).as_str(),
        ));
        w.write_event(Event::Empty(a)).map_err(pkg)?;
        for over in &instance.overrides {
            if over.start.is_none() && over.definition.is_none() {
                continue;
            }
            let mut lo = start("w:lvlOverride");
            lo.push_attribute(("w:ilvl", over.level.to_string().as_str()));
            w.write_event(Event::Start(lo)).map_err(pkg)?;
            if let Some(start_value) = over.start {
                let mut so = start("w:startOverride");
                so.push_attribute(("w:val", start_value.to_string().as_str()));
                w.write_event(Event::Empty(so)).map_err(pkg)?;
            }
            if let Some(definition) = &over.definition {
                write_level(&mut w, definition, tokens, &pictures)?;
            }
            w.write_event(Event::End(BytesEnd::new("w:lvlOverride")))
                .map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new("w:num")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:numbering")))
        .map_err(pkg)?;
    Ok((finish(w), own_media))
}

fn write_level(
    w: &mut Writer<Cursor<Vec<u8>>>,
    level: &NumberingLevel,
    tokens: &IdTokens,
    pictures: &BTreeMap<(MediaId, i32, i32), u32>,
) -> Result<(), ExportError> {
    let mut lvl = start("w:lvl");
    lvl.push_attribute(("w:ilvl", level.level.to_string().as_str()));
    if let Some(code) = &level.template_code {
        lvl.push_attribute(("w:tplc", code.as_str()));
    }
    if level.tentative {
        lvl.push_attribute(("w:tentative", "1"));
    }
    w.write_event(Event::Start(lvl)).map_err(pkg)?;
    let mut s = start("w:start");
    s.push_attribute(("w:val", level.start.to_string().as_str()));
    w.write_event(Event::Empty(s)).map_err(pkg)?;
    if let Some(format) = &level.num_fmt {
        let mut el = start("w:numFmt");
        el.push_attribute(("w:val", number_format_token(format)));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(restart) = level.lvl_restart {
        let mut el = start("w:lvlRestart");
        el.push_attribute(("w:val", restart.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(pstyle) = level.pstyle {
        let mut el = start("w:pStyle");
        el.push_attribute(("w:val", style_id_token(pstyle).as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if level.is_lgl {
        w.write_event(Event::Empty(start("w:isLgl"))).map_err(pkg)?;
    }
    if let Some(suffix) = level.suff {
        let mut el = start("w:suff");
        el.push_attribute(("w:val", level_suffix_token(suffix)));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(text) = &level.lvl_text {
        let mut el = start("w:lvlText");
        el.push_attribute(("w:val", text.as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(picture) = level.picture_bullet
        && let Some(id) = pictures.get(&(picture.media, picture.width, picture.height))
    {
        let mut el = start("w:lvlPicBulletId");
        el.push_attribute(("w:val", id.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(justification) = level.lvl_jc {
        let mut el = start("w:lvlJc");
        el.push_attribute(("w:val", level_jc_token(justification)));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(paragraph) = &level.paragraph_properties {
        if *paragraph == ParagraphProperties::default() {
            w.write_event(Event::Empty(start("w:pPr"))).map_err(pkg)?;
        } else {
            write_paragraph_properties(w, paragraph, None, tokens)?;
        }
    }
    if let Some(run) = &level.run_properties {
        if *run == RunProperties::default() {
            w.write_event(Event::Empty(start("w:rPr"))).map_err(pkg)?;
        } else {
            write_run_properties(w, run)?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("w:lvl")))
        .map_err(pkg)?;
    Ok(())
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

fn level_jc_token(justification: LevelJustification) -> &'static str {
    match justification {
        LevelJustification::Start => "left",
        LevelJustification::Center => "center",
        LevelJustification::End => "right",
    }
}

fn level_suffix_token(suffix: LevelSuffix) -> &'static str {
    match suffix {
        LevelSuffix::Tab => "tab",
        LevelSuffix::Space => "space",
        LevelSuffix::Nothing => "nothing",
    }
}

fn document_xml(
    document: &Document,
    available_media: &DefinitionMap<MediaId, MediaReference>,
    available_embedded: &BTreeSet<String>,
    media_rel_ids: BTreeSet<String>,
    doc_pr_ids: &DocPrIds,
    legacy: &LegacyVmlWrites,
) -> Result<(Vec<u8>, Vec<RelEntry>), ExportError> {
    let mut w = new_writer();
    let mut doc = start("w:document");
    doc.push_attribute(("xmlns:w", W_NS));
    doc.push_attribute(("xmlns:r", R_NS));
    doc.push_attribute(("xmlns:wp", WP_NS));
    doc.push_attribute(("xmlns:a", A_NS));
    doc.push_attribute(("xmlns:pic", PIC_NS));
    doc.push_attribute(("xmlns:wps", WPS_NS));
    doc.push_attribute(("xmlns:wpg", WPG_NS));
    doc.push_attribute(("xmlns:w14", W14_NS));
    doc.push_attribute(("xmlns:m", M_NS));
    doc.push_attribute(("xmlns:c", C_NS));
    doc.push_attribute(("xmlns:dgm", DGM_NS));
    doc.push_attribute(("xmlns:v", V_NS));
    doc.push_attribute(("xmlns:o", O_NS));
    declare_fold_namespaces(&mut doc);
    w.write_event(Event::Start(doc)).map_err(pkg)?;
    if let Some(color) = document.background() {
        let mut background = start("w:background");
        background.push_attribute((
            "w:color",
            format!("{:02X}{:02X}{:02X}", color.r, color.g, color.b).as_str(),
        ));
        w.write_event(Event::Empty(background)).map_err(pkg)?;
    }
    w.write_event(Event::Start(start("w:body"))).map_err(pkg)?;

    let mut ctx = Ctx {
        defs: document.definitions(),
        media: available_media,
        embedded_parts: Some(available_embedded),
        rels: RelBuilder::new(media_rel_ids),
        tokens: IdTokens::new(document.definitions(), available_media),
        doc_pr_ids,
        legacy,
    };
    for block in document.body() {
        write_block(&mut w, block, &mut ctx)?;
    }
    if let Some(section) = document.definitions().sections.last() {
        write_section_properties(
            &mut w,
            section,
            ctx.tokens.watermark_headers(section.id),
            ctx.tokens.form_protection(section.id),
        )?;
    }

    w.write_event(Event::End(BytesEnd::new("w:body")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:document")))
        .map_err(pkg)?;
    Ok((finish(w), ctx.rels.entries))
}

fn write_section_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    section: &SectionBoundary,
    watermark_headers: &[(HeaderFooterKind, String)],
    form_protection: Option<bool>,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("w:sectPr")))
        .map_err(pkg)?;
    for (references, element) in [
        (&section.headers, "w:headerReference"),
        (&section.footers, "w:footerReference"),
    ] {
        for reference in references {
            let mut el = start(element);
            el.push_attribute(("w:type", hf_kind_token(reference.kind)));
            el.push_attribute(("r:id", hf_rel_id(reference.reference).as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        if element == "w:headerReference" {
            for (kind, rel_id) in watermark_headers {
                let mut el = start(element);
                el.push_attribute(("w:type", hf_kind_token(*kind)));
                el.push_attribute(("r:id", rel_id.as_str()));
                w.write_event(Event::Empty(el)).map_err(pkg)?;
            }
        }
    }
    write_section_note_props(w, "w:footnotePr", &section.footnote_props)?;
    write_section_note_props(w, "w:endnotePr", &section.endnote_props)?;
    if let Some(section_type) = section.section_type {
        let mut el = start("w:type");
        el.push_attribute((
            "w:val",
            match section_type {
                SectionType::NextPage => "nextPage",
                SectionType::Continuous => "continuous",
                SectionType::EvenPage => "evenPage",
                SectionType::OddPage => "oddPage",
                SectionType::NextColumn => "nextColumn",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    let mut pg_sz = start("w:pgSz");
    pg_sz.push_attribute(("w:w", section.page_size.width_twips.to_string().as_str()));
    pg_sz.push_attribute(("w:h", section.page_size.height_twips.to_string().as_str()));
    if let Some(orientation) = section.orientation {
        pg_sz.push_attribute((
            "w:orient",
            match orientation {
                PageOrientation::Portrait => "portrait",
                PageOrientation::Landscape => "landscape",
            },
        ));
    }
    w.write_event(Event::Empty(pg_sz)).map_err(pkg)?;
    let mut pg_mar = start("w:pgMar");
    pg_mar.push_attribute(("w:top", section.page_margins.top_twips.to_string().as_str()));
    pg_mar.push_attribute((
        "w:bottom",
        section.page_margins.bottom_twips.to_string().as_str(),
    ));
    pg_mar.push_attribute((
        "w:left",
        section.page_margins.start_twips.to_string().as_str(),
    ));
    pg_mar.push_attribute((
        "w:right",
        section.page_margins.end_twips.to_string().as_str(),
    ));
    if let Some(header) = section.page_margins.header_twips {
        pg_mar.push_attribute(("w:header", header.to_string().as_str()));
    }
    if let Some(footer) = section.page_margins.footer_twips {
        pg_mar.push_attribute(("w:footer", footer.to_string().as_str()));
    }
    if let Some(gutter) = section.page_margins.gutter_twips {
        pg_mar.push_attribute(("w:gutter", gutter.to_string().as_str()));
    }
    w.write_event(Event::Empty(pg_mar)).map_err(pkg)?;
    if !section.paper_source.is_empty() {
        let mut el = start("w:paperSrc");
        if let Some(first) = section.paper_source.first {
            el.push_attribute(("w:first", first.to_string().as_str()));
        }
        if let Some(other) = section.paper_source.other {
            el.push_attribute(("w:other", other.to_string().as_str()));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if !section.page_borders.is_empty() {
        let borders = &section.page_borders;
        let mut el = start("w:pgBorders");
        if let Some(display) = borders.display {
            el.push_attribute((
                "w:display",
                match display {
                    PageBorderDisplay::AllPages => "allPages",
                    PageBorderDisplay::FirstPage => "firstPage",
                    PageBorderDisplay::NotFirstPage => "notFirstPage",
                },
            ));
        }
        if let Some(offset_from) = borders.offset_from {
            el.push_attribute((
                "w:offsetFrom",
                match offset_from {
                    PageBorderOffset::Page => "page",
                    PageBorderOffset::Text => "text",
                },
            ));
        }
        w.write_event(Event::Start(el)).map_err(pkg)?;
        for (edge, name) in [
            (&borders.top, "w:top"),
            (&borders.start, "w:left"),
            (&borders.bottom, "w:bottom"),
            (&borders.end, "w:right"),
        ] {
            if let Some(edge) = edge {
                write_border_edge(w, name, edge)?;
            }
        }
        w.write_event(Event::End(BytesEnd::new("w:pgBorders")))
            .map_err(pkg)?;
    }
    if !section.line_numbering.is_empty() {
        let line = &section.line_numbering;
        let mut el = start("w:lnNumType");
        if let Some(count_by) = line.count_by {
            el.push_attribute(("w:countBy", count_by.to_string().as_str()));
        }
        if let Some(start_num) = line.start {
            el.push_attribute(("w:start", start_num.to_string().as_str()));
        }
        if let Some(distance) = line.distance {
            el.push_attribute(("w:distance", distance.to_string().as_str()));
        }
        if let Some(restart) = line.restart {
            el.push_attribute((
                "w:restart",
                match restart {
                    LineNumberRestart::NewPage => "newPage",
                    LineNumberRestart::NewSection => "newSection",
                    LineNumberRestart::Continuous => "continuous",
                },
            ));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if !section.page_numbering.is_empty() {
        let mut el = start("w:pgNumType");
        if let Some(format) = &section.page_numbering.format {
            el.push_attribute(("w:fmt", number_format_token(format)));
        }
        if let Some(start_num) = section.page_numbering.start {
            el.push_attribute(("w:start", start_num.to_string().as_str()));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    let mut cols = start("w:cols");
    cols.push_attribute(("w:num", section.columns.count.to_string().as_str()));
    if let Some(equal_width) = section.columns.equal_width {
        cols.push_attribute(("w:equalWidth", if equal_width { "1" } else { "0" }));
    }
    if let Some(space) = section.columns.space_twips {
        cols.push_attribute(("w:space", space.to_string().as_str()));
    }
    if let Some(separator) = section.columns.separator {
        cols.push_attribute(("w:sep", if separator { "1" } else { "0" }));
    }
    if section.columns.columns.is_empty() {
        w.write_event(Event::Empty(cols)).map_err(pkg)?;
    } else {
        w.write_event(Event::Start(cols)).map_err(pkg)?;
        for def in &section.columns.columns {
            let mut col = start("w:col");
            col.push_attribute(("w:w", def.width_twips.to_string().as_str()));
            if let Some(space) = def.space_twips {
                col.push_attribute(("w:space", space.to_string().as_str()));
            }
            w.write_event(Event::Empty(col)).map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new("w:cols")))
            .map_err(pkg)?;
    }
    if let Some(protected) = form_protection {
        let mut el = start("w:formProt");
        el.push_attribute(("w:val", if protected { "true" } else { "false" }));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(alignment) = section.vertical_alignment {
        let mut el = start("w:vAlign");
        el.push_attribute((
            "w:val",
            match alignment {
                PageVerticalAlignment::Top => "top",
                PageVerticalAlignment::Center => "center",
                PageVerticalAlignment::Both => "both",
                PageVerticalAlignment::Bottom => "bottom",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(on) = section.title_page {
        let mut el = start("w:titlePg");
        if !on {
            el.push_attribute(("w:val", "0"));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(direction) = section.text_direction {
        let mut el = start("w:textDirection");
        el.push_attribute((
            "w:val",
            match direction {
                TextDirection::LrTb => "lrTb",
                TextDirection::TbRl => "tbRl",
                TextDirection::BtLr => "btLr",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if section.bidi {
        w.write_event(Event::Empty(start("w:bidi"))).map_err(pkg)?;
    }
    if !section.doc_grid.is_empty() {
        let mut el = start("w:docGrid");
        if let Some(grid_type) = section.doc_grid.grid_type {
            el.push_attribute((
                "w:type",
                match grid_type {
                    DocGridType::Default => "default",
                    DocGridType::Lines => "lines",
                    DocGridType::LinesAndChars => "linesAndChars",
                    DocGridType::SnapToChars => "snapToChars",
                },
            ));
        }
        if let Some(line_pitch) = section.doc_grid.line_pitch {
            el.push_attribute(("w:linePitch", line_pitch.to_string().as_str()));
        }
        if let Some(char_space) = section.doc_grid.char_space {
            el.push_attribute(("w:charSpace", char_space.to_string().as_str()));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(change) = &section.section_change {
        let mut el = start("w:sectPrChange");
        if let Some(author) = &change.author {
            el.push_attribute(("w:author", author.as_str()));
        }
        if let Some(date) = &change.date {
            el.push_attribute(("w:date", date.as_str()));
        }
        if let Some(revision_id) = &change.revision_id {
            el.push_attribute(("w:id", revision_id.as_str()));
        }
        w.write_event(Event::Start(el)).map_err(pkg)?;
        write_section_properties(w, change.prior.as_ref(), &[], None)?;
        w.write_event(Event::End(BytesEnd::new("w:sectPrChange")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:sectPr")))
        .map_err(pkg)?;
    Ok(())
}

fn write_section_note_props(
    w: &mut Writer<Cursor<Vec<u8>>>,
    tag: &str,
    props: &NoteProperties,
) -> Result<(), ExportError> {
    if props.is_empty() {
        return Ok(());
    }
    w.write_event(Event::Start(start(tag))).map_err(pkg)?;
    if let Some(position) = props.position {
        let mut el = start("w:pos");
        el.push_attribute((
            "w:val",
            match position {
                NotePosition::PageBottom => "pageBottom",
                NotePosition::BeneathText => "beneathText",
                NotePosition::SectionEnd => "sectEnd",
                NotePosition::DocumentEnd => "docEnd",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(format) = &props.number_format {
        let mut el = start("w:numFmt");
        el.push_attribute(("w:val", number_format_token(format)));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(start_num) = props.number_start {
        let mut el = start("w:numStart");
        el.push_attribute(("w:val", start_num.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(restart) = props.number_restart {
        let mut el = start("w:numRestart");
        el.push_attribute((
            "w:val",
            match restart {
                NoteNumberRestart::Continuous => "continuous",
                NoteNumberRestart::EachSection => "eachSect",
                NoteNumberRestart::EachPage => "eachPage",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
    Ok(())
}

fn write_field_prologue(
    w: &mut Writer<Cursor<Vec<u8>>>,
    instruction: &str,
    update: FieldUpdateState,
    form: Option<&FormFieldData>,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    let mut begin = start("w:fldChar");
    begin.push_attribute(("w:fldCharType", "begin"));
    if update.locked {
        begin.push_attribute(("w:fldLock", "true"));
    }
    if update.dirty {
        begin.push_attribute(("w:dirty", "true"));
    }
    match form {
        Some(form) => {
            w.write_event(Event::Start(begin)).map_err(pkg)?;
            write_form_field_data(w, form)?;
            w.write_event(Event::End(BytesEnd::new("w:fldChar")))
                .map_err(pkg)?;
        }
        None => w.write_event(Event::Empty(begin)).map_err(pkg)?,
    }
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    let mut instr = start("w:instrText");
    instr.push_attribute(("xml:space", "preserve"));
    w.write_event(Event::Start(instr)).map_err(pkg)?;
    w.write_event(Event::Text(BytesText::new(&strip_xml_forbidden(
        instruction,
    ))))
    .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:instrText")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    let mut separate = start("w:fldChar");
    separate.push_attribute(("w:fldCharType", "separate"));
    w.write_event(Event::Empty(separate)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    Ok(())
}

fn write_field_epilogue(w: &mut Writer<Cursor<Vec<u8>>>) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    let mut end = start("w:fldChar");
    end.push_attribute(("w:fldCharType", "end"));
    w.write_event(Event::Empty(end)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    Ok(())
}

fn write_form_field_data(
    w: &mut Writer<Cursor<Vec<u8>>>,
    form: &FormFieldData,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("w:ffData")))
        .map_err(pkg)?;
    write_ff_string(w, "w:name", form.name.as_deref())?;
    write_ff_on_off(w, "w:enabled", form.enabled)?;
    write_ff_on_off(w, "w:calcOnExit", form.calc_on_exit)?;
    write_ff_string(w, "w:entryMacro", form.entry_macro.as_deref())?;
    write_ff_string(w, "w:exitMacro", form.exit_macro.as_deref())?;
    write_ff_string(w, "w:helpText", form.help_text.as_deref())?;
    write_ff_string(w, "w:statusText", form.status_text.as_deref())?;
    match &form.kind {
        FormFieldKind::TextInput(text) => {
            w.write_event(Event::Start(start("w:textInput")))
                .map_err(pkg)?;
            if let Some(text_type) = text.text_type {
                let mut el = start("w:type");
                el.push_attribute(("w:val", form_text_type_token(text_type)));
                w.write_event(Event::Empty(el)).map_err(pkg)?;
            }
            write_ff_string(w, "w:default", text.default.as_deref())?;
            if let Some(max_length) = text.max_length {
                let mut el = start("w:maxLength");
                el.push_attribute(("w:val", max_length.to_string().as_str()));
                w.write_event(Event::Empty(el)).map_err(pkg)?;
            }
            write_ff_string(w, "w:format", text.format.as_deref())?;
            w.write_event(Event::End(BytesEnd::new("w:textInput")))
                .map_err(pkg)?;
        }
        FormFieldKind::CheckBox(check) => {
            w.write_event(Event::Start(start("w:checkBox")))
                .map_err(pkg)?;
            match check.size {
                Some(FormCheckBoxSize::Explicit(half_points)) => {
                    let mut el = start("w:size");
                    el.push_attribute(("w:val", half_points.to_string().as_str()));
                    w.write_event(Event::Empty(el)).map_err(pkg)?;
                }
                Some(FormCheckBoxSize::Auto) => {
                    w.write_event(Event::Empty(start("w:sizeAuto")))
                        .map_err(pkg)?;
                }
                None => {}
            }
            write_ff_on_off(w, "w:default", check.default)?;
            write_ff_on_off(w, "w:checked", check.checked)?;
            w.write_event(Event::End(BytesEnd::new("w:checkBox")))
                .map_err(pkg)?;
        }
        FormFieldKind::DropDown(list) => {
            w.write_event(Event::Start(start("w:ddList")))
                .map_err(pkg)?;
            if let Some(result) = list.result {
                let mut el = start("w:result");
                el.push_attribute(("w:val", result.to_string().as_str()));
                w.write_event(Event::Empty(el)).map_err(pkg)?;
            }
            for entry in &list.entries {
                let mut el = start("w:listEntry");
                el.push_attribute(("w:val", entry.as_str()));
                w.write_event(Event::Empty(el)).map_err(pkg)?;
            }
            w.write_event(Event::End(BytesEnd::new("w:ddList")))
                .map_err(pkg)?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("w:ffData")))
        .map_err(pkg)?;
    Ok(())
}

fn write_ff_string(
    w: &mut Writer<Cursor<Vec<u8>>>,
    name: &'static str,
    value: Option<&str>,
) -> Result<(), ExportError> {
    if let Some(value) = value {
        let mut el = start(name);
        el.push_attribute(("w:val", value));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    Ok(())
}

fn write_ff_on_off(
    w: &mut Writer<Cursor<Vec<u8>>>,
    name: &'static str,
    value: Option<bool>,
) -> Result<(), ExportError> {
    if let Some(value) = value {
        let mut el = start(name);
        if !value {
            el.push_attribute(("w:val", "0"));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    Ok(())
}

fn form_text_type_token(text_type: FormTextType) -> &'static str {
    match text_type {
        FormTextType::Regular => "regular",
        FormTextType::Number => "number",
        FormTextType::Date => "date",
        FormTextType::CurrentTime => "currentTime",
        FormTextType::CurrentDate => "currentDate",
        FormTextType::Calculation => "calculated",
    }
}

fn write_block(
    w: &mut Writer<Cursor<Vec<u8>>>,
    block: &BlockNode,
    ctx: &mut Ctx,
) -> Result<(), ExportError> {
    match block {
        BlockNode::Paragraph(paragraph) => write_paragraph(
            w,
            &paragraph.properties,
            &paragraph.inlines,
            ctx,
            None,
            None,
        ),
        BlockNode::Table(table) => write_table(w, table, ctx),
        BlockNode::Sdt(sdt) => {
            w.write_event(Event::Start(start("w:sdt"))).map_err(pkg)?;
            write_sdt_properties(w, &sdt.properties)?;
            w.write_event(Event::Start(start("w:sdtContent")))
                .map_err(pkg)?;
            for inner in &sdt.blocks {
                write_block(w, inner, ctx)?;
            }
            w.write_event(Event::End(BytesEnd::new("w:sdtContent")))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:sdt")))
                .map_err(pkg)?;
            Ok(())
        }
        BlockNode::AltChunk(chunk) => write_alt_chunk(w, chunk),
    }
}

fn write_alt_chunk(w: &mut Writer<Cursor<Vec<u8>>>, chunk: &AltChunk) -> Result<(), ExportError> {
    let mut el = start("w:altChunk");
    el.push_attribute(("r:id", chunk.part.relationship_id.as_str()));
    match chunk.properties.match_source {
        None => {
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        Some(match_source) => {
            w.write_event(Event::Start(el)).map_err(pkg)?;
            w.write_event(Event::Start(start("w:altChunkPr")))
                .map_err(pkg)?;
            let mut match_src = start("w:matchSrc");
            match_src.push_attribute(("w:val", if match_source { "true" } else { "false" }));
            w.write_event(Event::Empty(match_src)).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:altChunkPr")))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:altChunk")))
                .map_err(pkg)?;
        }
    }
    Ok(())
}

fn write_table(
    w: &mut Writer<Cursor<Vec<u8>>>,
    table: &Table,
    ctx: &mut Ctx,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("w:tbl"))).map_err(pkg)?;
    write_table_properties(w, &table.properties)?;
    if !table.grid.is_empty() || table.grid_change.is_some() {
        w.write_event(Event::Start(start("w:tblGrid")))
            .map_err(pkg)?;
        write_grid_columns(w, &table.grid)?;
        if let Some(change) = &table.grid_change {
            let mut el = start("w:tblGridChange");
            push_prop_change_attrs(&mut el, change);
            w.write_event(Event::Start(el)).map_err(pkg)?;
            w.write_event(Event::Start(start("w:tblGrid")))
                .map_err(pkg)?;
            write_grid_columns(w, change.prior.as_ref())?;
            w.write_event(Event::End(BytesEnd::new("w:tblGrid")))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:tblGridChange")))
                .map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new("w:tblGrid")))
            .map_err(pkg)?;
    }
    for row in &table.rows {
        write_row(w, row, ctx)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:tbl")))
        .map_err(pkg)?;
    Ok(())
}

fn write_grid_columns(
    w: &mut Writer<Cursor<Vec<u8>>>,
    columns: &[GridColumn],
) -> Result<(), ExportError> {
    for column in columns {
        let mut col = start("w:gridCol");
        if let Some(width) = column.width_twips {
            col.push_attribute(("w:w", width.to_string().as_str()));
        }
        w.write_event(Event::Empty(col)).map_err(pkg)?;
    }
    Ok(())
}

fn push_prop_change_attrs<P>(el: &mut BytesStart<'_>, change: &PropChange<P>) {
    if let Some(author) = &change.author {
        el.push_attribute(("w:author", author.as_str()));
    }
    if let Some(date) = &change.date {
        el.push_attribute(("w:date", date.as_str()));
    }
    if let Some(id) = &change.revision_id {
        el.push_attribute(("w:id", id.as_str()));
    }
}

fn write_mark_revision(
    w: &mut Writer<Cursor<Vec<u8>>>,
    revision: &MarkRevision,
    insertion: &str,
    deletion: &str,
) -> Result<(), ExportError> {
    let mut el = start(match revision.kind {
        MarkRevisionKind::Insertion => insertion,
        MarkRevisionKind::Deletion => deletion,
    });
    if let Some(author) = &revision.author {
        el.push_attribute(("w:author", author.as_str()));
    }
    if let Some(date) = &revision.date {
        el.push_attribute(("w:date", date.as_str()));
    }
    if let Some(id) = &revision.revision_id {
        el.push_attribute(("w:id", id.as_str()));
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn cell_merge_annotation_token(annotation: CellMergeAnnotation) -> &'static str {
    match annotation {
        CellMergeAnnotation::Cont => "cont",
        CellMergeAnnotation::Rest => "rest",
    }
}

fn write_cell_merge(
    w: &mut Writer<Cursor<Vec<u8>>>,
    merge: &CellMergeRevision,
) -> Result<(), ExportError> {
    let mut el = start("w:cellMerge");
    if let Some(author) = &merge.author {
        el.push_attribute(("w:author", author.as_str()));
    }
    if let Some(date) = &merge.date {
        el.push_attribute(("w:date", date.as_str()));
    }
    if let Some(id) = &merge.revision_id {
        el.push_attribute(("w:id", id.as_str()));
    }
    if let Some(vmerge) = merge.vmerge {
        el.push_attribute(("w:vMerge", cell_merge_annotation_token(vmerge)));
    }
    if let Some(vmerge_orig) = merge.vmerge_orig {
        el.push_attribute(("w:vMergeOrig", cell_merge_annotation_token(vmerge_orig)));
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn write_table_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    properties: &TableProperties,
) -> Result<(), ExportError> {
    if *properties == TableProperties::default() {
        return Ok(());
    }
    w.write_event(Event::Start(start("w:tblPr"))).map_err(pkg)?;
    if let Some(style_ref) = properties.style_ref {
        let mut el = start("w:tblStyle");
        el.push_attribute(("w:val", style_id_token(style_ref).as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(float) = &properties.float_position {
        write_table_float_position(w, float)?;
    }
    if let Some(overlap) = properties.overlap {
        let mut el = start("w:tblOverlap");
        el.push_attribute((
            "w:val",
            match overlap {
                TableOverlap::Never => "never",
                TableOverlap::Overlap => "overlap",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if properties.tbl_bidi_visual {
        w.write_event(Event::Empty(start("w:bidiVisual")))
            .map_err(pkg)?;
    }
    if let Some(size) = properties.row_band_size {
        let mut el = start("w:tblStyleRowBandSize");
        el.push_attribute(("w:val", size.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(size) = properties.col_band_size {
        let mut el = start("w:tblStyleColBandSize");
        el.push_attribute(("w:val", size.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(alignment) = properties.alignment {
        let mut jc = start("w:jc");
        jc.push_attribute(("w:val", alignment_token(alignment)));
        w.write_event(Event::Empty(jc)).map_err(pkg)?;
    }
    if let Some(width) = properties.width {
        write_table_width(w, "w:tblW", width)?;
    }
    if let Some(spacing) = properties.cell_spacing_twips {
        let mut el = start("w:tblCellSpacing");
        el.push_attribute(("w:type", "dxa"));
        el.push_attribute(("w:w", spacing.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(indent) = properties.indent_twips {
        let mut el = start("w:tblInd");
        el.push_attribute(("w:type", "dxa"));
        el.push_attribute(("w:w", indent.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(layout) = properties.layout {
        let mut el = start("w:tblLayout");
        el.push_attribute((
            "w:type",
            match layout {
                TableLayout::Fixed => "fixed",
                TableLayout::Autofit => "autofit",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if !properties.look.is_empty() {
        let look = &properties.look;
        let mut el = start("w:tblLook");
        for (on, name) in [
            (look.first_row, "w:firstRow"),
            (look.last_row, "w:lastRow"),
            (look.first_column, "w:firstColumn"),
            (look.last_column, "w:lastColumn"),
            (look.no_h_band, "w:noHBand"),
            (look.no_v_band, "w:noVBand"),
        ] {
            if on {
                el.push_attribute((name, "1"));
            }
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    write_borders(w, "w:tblBorders", &properties.borders)?;
    write_shading(w, &properties.shading)?;
    write_margins(w, "w:tblCellMar", &properties.cell_margins)?;
    if let Some(caption) = &properties.caption {
        let mut el = start("w:tblCaption");
        el.push_attribute(("w:val", caption.as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(description) = &properties.description {
        let mut el = start("w:tblDescription");
        el.push_attribute(("w:val", description.as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(change) = &properties.prop_change {
        let mut el = start("w:tblPrChange");
        push_prop_change_attrs(&mut el, change);
        w.write_event(Event::Start(el)).map_err(pkg)?;
        if change.prior.as_ref() == &TableProperties::default() {
            w.write_event(Event::Empty(start("w:tblPr"))).map_err(pkg)?;
        } else {
            write_table_properties(w, change.prior.as_ref())?;
        }
        w.write_event(Event::End(BytesEnd::new("w:tblPrChange")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:tblPr")))
        .map_err(pkg)?;
    Ok(())
}

fn write_table_float_position(
    w: &mut Writer<Cursor<Vec<u8>>>,
    float: &TableFloatPosition,
) -> Result<(), ExportError> {
    let anchor_token = |anchor: TableAnchor| match anchor {
        TableAnchor::Text => "text",
        TableAnchor::Margin => "margin",
        TableAnchor::Page => "page",
    };
    let mut el = start("w:tblpPr");
    if let Some(v) = float.left_from_text_twips {
        el.push_attribute(("w:leftFromText", v.to_string().as_str()));
    }
    if let Some(v) = float.right_from_text_twips {
        el.push_attribute(("w:rightFromText", v.to_string().as_str()));
    }
    if let Some(v) = float.top_from_text_twips {
        el.push_attribute(("w:topFromText", v.to_string().as_str()));
    }
    if let Some(v) = float.bottom_from_text_twips {
        el.push_attribute(("w:bottomFromText", v.to_string().as_str()));
    }
    if let Some(anchor) = float.vert_anchor {
        el.push_attribute(("w:vertAnchor", anchor_token(anchor)));
    }
    if let Some(anchor) = float.horz_anchor {
        el.push_attribute(("w:horzAnchor", anchor_token(anchor)));
    }
    if let Some(spec) = float.x_spec {
        el.push_attribute((
            "w:tblpXSpec",
            match spec {
                TableXAlign::Left => "left",
                TableXAlign::Center => "center",
                TableXAlign::Right => "right",
                TableXAlign::Inside => "inside",
                TableXAlign::Outside => "outside",
            },
        ));
    }
    if let Some(v) = float.tbl_px_twips {
        el.push_attribute(("w:tblpX", v.to_string().as_str()));
    }
    if let Some(spec) = float.y_spec {
        el.push_attribute((
            "w:tblpYSpec",
            match spec {
                TableYAlign::Inline => "inline",
                TableYAlign::Top => "top",
                TableYAlign::Center => "center",
                TableYAlign::Bottom => "bottom",
                TableYAlign::Inside => "inside",
                TableYAlign::Outside => "outside",
            },
        ));
    }
    if let Some(v) = float.tbl_py_twips {
        el.push_attribute(("w:tblpY", v.to_string().as_str()));
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn write_row(
    w: &mut Writer<Cursor<Vec<u8>>>,
    row: &TableRow,
    ctx: &mut Ctx,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("w:tr"))).map_err(pkg)?;
    write_row_properties(w, &row.properties)?;
    for cell in &row.cells {
        write_cell(w, cell, ctx)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:tr")))
        .map_err(pkg)?;
    Ok(())
}

fn write_cnf_style(
    w: &mut Writer<Cursor<Vec<u8>>>,
    conditional_format: Option<CnfStyle>,
) -> Result<(), ExportError> {
    let Some(cnf) = conditional_format else {
        return Ok(());
    };
    let mut val = String::with_capacity(12);
    for on in [
        cnf.first_row,
        cnf.last_row,
        cnf.first_column,
        cnf.last_column,
        cnf.odd_v_band,
        cnf.even_v_band,
        cnf.odd_h_band,
        cnf.even_h_band,
        cnf.first_row_first_column,
        cnf.first_row_last_column,
        cnf.last_row_first_column,
        cnf.last_row_last_column,
    ] {
        val.push(if on { '1' } else { '0' });
    }
    let mut el = start("w:cnfStyle");
    el.push_attribute(("w:val", val.as_str()));
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn write_row_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    properties: &TableRowProperties,
) -> Result<(), ExportError> {
    if *properties == TableRowProperties::default() {
        return Ok(());
    }
    w.write_event(Event::Start(start("w:trPr"))).map_err(pkg)?;
    write_cnf_style(w, properties.conditional_format)?;
    if let Some(count) = properties.grid_before {
        let mut el = start("w:gridBefore");
        el.push_attribute(("w:val", count.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(count) = properties.grid_after {
        let mut el = start("w:gridAfter");
        el.push_attribute(("w:val", count.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(width) = properties.w_before {
        write_table_width(w, "w:wBefore", width)?;
    }
    if let Some(width) = properties.w_after {
        write_table_width(w, "w:wAfter", width)?;
    }
    if !properties.height.is_empty() {
        let mut el = start("w:trHeight");
        if let Some(value) = properties.height.value_twips {
            el.push_attribute(("w:val", value.to_string().as_str()));
        }
        if let Some(rule) = properties.height.rule {
            el.push_attribute((
                "w:hRule",
                match rule {
                    HeightRule::Auto => "auto",
                    HeightRule::AtLeast => "atLeast",
                    HeightRule::Exact => "exact",
                },
            ));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if properties.cant_split {
        w.write_event(Event::Empty(start("w:cantSplit")))
            .map_err(pkg)?;
    }
    if properties.header {
        w.write_event(Event::Empty(start("w:tblHeader")))
            .map_err(pkg)?;
    }
    if let Some(spacing) = properties.cell_spacing_twips {
        let mut el = start("w:tblCellSpacing");
        el.push_attribute(("w:type", "dxa"));
        el.push_attribute(("w:w", spacing.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(alignment) = properties.alignment {
        let mut el = start("w:jc");
        el.push_attribute(("w:val", alignment_token(alignment)));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(revision) = &properties.row_revision {
        write_mark_revision(w, revision, "w:ins", "w:del")?;
    }
    if let Some(change) = &properties.prop_change {
        let mut el = start("w:trPrChange");
        push_prop_change_attrs(&mut el, change);
        w.write_event(Event::Start(el)).map_err(pkg)?;
        if change.prior.as_ref() == &TableRowProperties::default() {
            w.write_event(Event::Empty(start("w:trPr"))).map_err(pkg)?;
        } else {
            write_row_properties(w, change.prior.as_ref())?;
        }
        w.write_event(Event::End(BytesEnd::new("w:trPrChange")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:trPr")))
        .map_err(pkg)?;
    Ok(())
}

fn write_cell(
    w: &mut Writer<Cursor<Vec<u8>>>,
    cell: &TableCell,
    ctx: &mut Ctx,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("w:tc"))).map_err(pkg)?;
    write_cell_properties(w, &cell.properties)?;
    for block in &cell.blocks {
        write_block(w, block, ctx)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:tc")))
        .map_err(pkg)?;
    Ok(())
}

fn write_cell_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    properties: &TableCellProperties,
) -> Result<(), ExportError> {
    if *properties == TableCellProperties::default() {
        return Ok(());
    }
    w.write_event(Event::Start(start("w:tcPr"))).map_err(pkg)?;
    write_cnf_style(w, properties.conditional_format)?;
    if let Some(width) = properties.width {
        write_table_width(w, "w:tcW", width)?;
    }
    if let Some(span) = properties.grid_span {
        let mut el = start("w:gridSpan");
        el.push_attribute(("w:val", span.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(merge) = properties.vertical_merge {
        let mut el = start("w:vMerge");
        if merge == VerticalMerge::Restart {
            el.push_attribute(("w:val", "restart"));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    write_borders(w, "w:tcBorders", &properties.borders)?;
    write_shading(w, &properties.shading)?;
    write_margins(w, "w:tcMar", &properties.margins)?;
    if let Some(alignment) = properties.vertical_alignment {
        let mut el = start("w:vAlign");
        el.push_attribute((
            "w:val",
            match alignment {
                CellVerticalAlignment::Top => "top",
                CellVerticalAlignment::Center => "center",
                CellVerticalAlignment::Bottom => "bottom",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if properties.no_wrap {
        w.write_event(Event::Empty(start("w:noWrap")))
            .map_err(pkg)?;
    }
    if let Some(direction) = properties.text_direction {
        let mut el = start("w:textDirection");
        el.push_attribute((
            "w:val",
            match direction {
                TextDirection::LrTb => "lrTb",
                TextDirection::TbRl => "tbRl",
                TextDirection::BtLr => "btLr",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if properties.fit_text {
        w.write_event(Event::Empty(start("w:tcFitText")))
            .map_err(pkg)?;
    }
    if properties.hide_mark {
        w.write_event(Event::Empty(start("w:hideMark")))
            .map_err(pkg)?;
    }
    if let Some(revision) = &properties.cell_revision {
        write_mark_revision(w, revision, "w:cellIns", "w:cellDel")?;
    }
    if let Some(merge) = &properties.cell_merge {
        write_cell_merge(w, merge)?;
    }
    if let Some(change) = &properties.prop_change {
        let mut el = start("w:tcPrChange");
        push_prop_change_attrs(&mut el, change);
        w.write_event(Event::Start(el)).map_err(pkg)?;
        if change.prior.as_ref() == &TableCellProperties::default() {
            w.write_event(Event::Empty(start("w:tcPr"))).map_err(pkg)?;
        } else {
            write_cell_properties(w, change.prior.as_ref())?;
        }
        w.write_event(Event::End(BytesEnd::new("w:tcPrChange")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:tcPr")))
        .map_err(pkg)?;
    Ok(())
}

fn write_borders(
    w: &mut Writer<Cursor<Vec<u8>>>,
    container: &str,
    borders: &TableBorders,
) -> Result<(), ExportError> {
    if borders.is_empty() {
        return Ok(());
    }
    w.write_event(Event::Start(start(container))).map_err(pkg)?;
    for (edge, name) in [
        (&borders.top, "w:top"),
        (&borders.start, "w:start"),
        (&borders.bottom, "w:bottom"),
        (&borders.end, "w:end"),
        (&borders.inside_h, "w:insideH"),
        (&borders.inside_v, "w:insideV"),
    ] {
        if let Some(edge) = edge {
            write_border_edge(w, name, edge)?;
        }
    }
    w.write_event(Event::End(BytesEnd::new(container)))
        .map_err(pkg)?;
    Ok(())
}

fn write_border_edge(
    w: &mut Writer<Cursor<Vec<u8>>>,
    name: &str,
    edge: &BorderEdge,
) -> Result<(), ExportError> {
    let mut el = start(name);
    el.push_attribute(("w:val", edge.style.as_str()));
    if let Some(size) = edge.size_eighth_points {
        el.push_attribute(("w:sz", size.to_string().as_str()));
    }
    if let Some(color) = &edge.color {
        el.push_attribute(("w:color", rgb_hex(color).as_str()));
    }
    if let Some(theme) = &edge.theme_color {
        el.push_attribute(("w:themeColor", theme_color_token(theme.slot)));
        let tint = theme.theme_tint.map(|tint| format!("{tint:02X}"));
        if let Some(tint) = &tint {
            el.push_attribute(("w:themeTint", tint.as_str()));
        }
        let shade = theme.theme_shade.map(|shade| format!("{shade:02X}"));
        if let Some(shade) = &shade {
            el.push_attribute(("w:themeShade", shade.as_str()));
        }
    }
    if let Some(space) = edge.space_points {
        el.push_attribute(("w:space", space.to_string().as_str()));
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn write_margins(
    w: &mut Writer<Cursor<Vec<u8>>>,
    container: &str,
    margins: &crate::docs::model::v1::CellMargins,
) -> Result<(), ExportError> {
    if margins.is_empty() {
        return Ok(());
    }
    w.write_event(Event::Start(start(container))).map_err(pkg)?;
    for (value, name) in [
        (margins.top_twips, "w:top"),
        (margins.start_twips, "w:start"),
        (margins.bottom_twips, "w:bottom"),
        (margins.end_twips, "w:end"),
    ] {
        if let Some(value) = value {
            let mut el = start(name);
            el.push_attribute(("w:type", "dxa"));
            el.push_attribute(("w:w", value.to_string().as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
    }
    w.write_event(Event::End(BytesEnd::new(container)))
        .map_err(pkg)?;
    Ok(())
}

fn write_shading(
    w: &mut Writer<Cursor<Vec<u8>>>,
    shading: &crate::docs::model::v1::Shading,
) -> Result<(), ExportError> {
    if shading.is_empty() {
        return Ok(());
    }
    let mut el = start("w:shd");
    el.push_attribute(("w:val", "clear"));
    el.push_attribute(("w:color", "auto"));
    let tint_str;
    let shade_str;
    if let Some(theme) = &shading.theme_fill {
        el.push_attribute(("w:themeFill", theme_color_token(theme.slot)));
        if let Some(tint) = theme.theme_tint {
            tint_str = format!("{tint:02X}");
            el.push_attribute(("w:themeFillTint", tint_str.as_str()));
        }
        if let Some(shade) = theme.theme_shade {
            shade_str = format!("{shade:02X}");
            el.push_attribute(("w:themeFillShade", shade_str.as_str()));
        }
    }
    let fill_str;
    if let Some(fill) = &shading.fill {
        fill_str = rgb_hex(fill);
        el.push_attribute(("w:fill", fill_str.as_str()));
    } else if shading.fill_none {
        el.push_attribute(("w:fill", "auto"));
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn rgb_hex(color: &RgbColor) -> String {
    format!("{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

fn theme_color_token(slot: ThemeColorRef) -> &'static str {
    match slot {
        ThemeColorRef::Dark1 => "dark1",
        ThemeColorRef::Light1 => "light1",
        ThemeColorRef::Dark2 => "dark2",
        ThemeColorRef::Light2 => "light2",
        ThemeColorRef::Accent1 => "accent1",
        ThemeColorRef::Accent2 => "accent2",
        ThemeColorRef::Accent3 => "accent3",
        ThemeColorRef::Accent4 => "accent4",
        ThemeColorRef::Accent5 => "accent5",
        ThemeColorRef::Accent6 => "accent6",
        ThemeColorRef::Hyperlink => "hyperlink",
        ThemeColorRef::FollowedHyperlink => "followedHyperlink",
    }
}

fn write_paragraph(
    w: &mut Writer<Cursor<Vec<u8>>>,
    properties: &ParagraphProperties,
    inlines: &[InlineNode],
    ctx: &mut Ctx,
    para_id: Option<&str>,
    watermark: Option<&WatermarkShape<'_>>,
) -> Result<(), ExportError> {
    let mut p = start("w:p");
    if let Some(para_id) = para_id {
        p.push_attribute(("w14:paraId", para_id));
    }
    w.write_event(Event::Start(p)).map_err(pkg)?;
    let section = properties
        .section_break
        .and_then(|id| ctx.defs.sections.iter().find(|boundary| boundary.id == id));
    write_paragraph_properties(w, properties, section, &ctx.tokens)?;
    if let Some(shape) = watermark {
        write_watermark_run(w, shape)?;
    }
    write_inlines(w, inlines, ctx, false)?;
    w.write_event(Event::End(BytesEnd::new("w:p")))
        .map_err(pkg)?;
    Ok(())
}

fn write_paragraph_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    properties: &ParagraphProperties,
    section: Option<&SectionBoundary>,
    tokens: &IdTokens,
) -> Result<(), ExportError> {
    if *properties == ParagraphProperties::default() {
        return Ok(());
    }
    w.write_event(Event::Start(start("w:pPr"))).map_err(pkg)?;
    if let Some(style_ref) = properties.style_ref {
        let mut el = start("w:pStyle");
        el.push_attribute(("w:val", style_id_token(style_ref).as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(numbering) = &properties.numbering {
        w.write_event(Event::Start(start("w:numPr"))).map_err(pkg)?;
        let mut ilvl = start("w:ilvl");
        ilvl.push_attribute(("w:val", numbering.level.to_string().as_str()));
        w.write_event(Event::Empty(ilvl)).map_err(pkg)?;
        let mut num_id = start("w:numId");
        num_id.push_attribute(("w:val", tokens.numbering(numbering.instance).as_str()));
        w.write_event(Event::Empty(num_id)).map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("w:numPr")))
            .map_err(pkg)?;
    } else if properties.numbering_none {
        w.write_event(Event::Start(start("w:numPr"))).map_err(pkg)?;
        let mut num_id = start("w:numId");
        num_id.push_attribute(("w:val", "0"));
        w.write_event(Event::Empty(num_id)).map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("w:numPr")))
            .map_err(pkg)?;
    }
    if let Some(alignment) = properties.alignment {
        let mut jc = start("w:jc");
        jc.push_attribute(("w:val", alignment_token(alignment)));
        w.write_event(Event::Empty(jc)).map_err(pkg)?;
    }
    if let Some(indent) = &properties.indentation {
        let mut el = start("w:ind");
        if let Some(v) = indent.start_twips {
            el.push_attribute(("w:start", v.to_string().as_str()));
        }
        if let Some(v) = indent.end_twips {
            el.push_attribute(("w:end", v.to_string().as_str()));
        }
        if let Some(v) = indent.first_line_twips {
            el.push_attribute(("w:firstLine", v.to_string().as_str()));
        }
        if let Some(v) = indent.hanging_twips {
            el.push_attribute(("w:hanging", v.to_string().as_str()));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    for (value, name) in [
        (properties.keep_next, "w:keepNext"),
        (properties.keep_lines, "w:keepLines"),
        (properties.page_break_before, "w:pageBreakBefore"),
        (properties.contextual_spacing, "w:contextualSpacing"),
        (properties.suppress_line_numbers, "w:suppressLineNumbers"),
    ] {
        if let Some(on) = value {
            let mut el = start(name);
            if !on {
                el.push_attribute(("w:val", "0"));
            }
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
    }
    if let Some(frame) = &properties.drop_cap_frame {
        write_drop_cap_frame(w, frame)?;
    }
    for (value, name) in [
        (properties.widow_control, "w:widowControl"),
        (properties.bidi, "w:bidi"),
        (properties.word_wrap, "w:wordWrap"),
        (properties.kinsoku, "w:kinsoku"),
        (properties.snap_to_grid, "w:snapToGrid"),
        (properties.mirror_indents, "w:mirrorIndents"),
        (properties.adjust_right_ind, "w:adjustRightInd"),
        (properties.suppress_auto_hyphens, "w:suppressAutoHyphens"),
        (properties.overflow_punct, "w:overflowPunct"),
        (properties.top_line_punct, "w:topLinePunct"),
        (properties.auto_space_de, "w:autoSpaceDE"),
        (properties.auto_space_dn, "w:autoSpaceDN"),
    ] {
        if let Some(on) = value {
            let mut el = start(name);
            if !on {
                el.push_attribute(("w:val", "0"));
            }
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
    }
    if let Some(alignment) = properties.text_alignment {
        let mut el = start("w:textAlignment");
        el.push_attribute((
            "w:val",
            match alignment {
                VerticalTextAlignment::Auto => "auto",
                VerticalTextAlignment::Baseline => "baseline",
                VerticalTextAlignment::Bottom => "bottom",
                VerticalTextAlignment::Center => "center",
                VerticalTextAlignment::Top => "top",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(level) = properties.outline_level {
        let mut el = start("w:outlineLvl");
        el.push_attribute(("w:val", level.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(collapsed) = properties.collapsed {
        let mut el = start("w15:collapsed");
        if !collapsed {
            el.push_attribute(("w:val", "0"));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(spacing) = &properties.spacing {
        let mut el = start("w:spacing");
        if let Some(before) = spacing.before_twips {
            el.push_attribute(("w:before", before.to_string().as_str()));
        }
        if let Some(before_auto) = spacing.before_auto {
            el.push_attribute(("w:beforeAutospacing", if before_auto { "1" } else { "0" }));
        }
        if let Some(after) = spacing.after_twips {
            el.push_attribute(("w:after", after.to_string().as_str()));
        }
        if let Some(after_auto) = spacing.after_auto {
            el.push_attribute(("w:afterAutospacing", if after_auto { "1" } else { "0" }));
        }
        match spacing.line_rule {
            Some(rule) => {
                if let Some(twips) = spacing.line_twips {
                    let name = match rule {
                        LineRule::Auto => "auto",
                        LineRule::AtLeast => "atLeast",
                        LineRule::Exact => "exact",
                    };
                    el.push_attribute(("w:line", twips.to_string().as_str()));
                    el.push_attribute(("w:lineRule", name));
                }
            }
            None => {
                if let Some(percent) = spacing.line_percent {
                    let line = (u64::from(percent) * 240).div_ceil(100);
                    el.push_attribute(("w:line", line.to_string().as_str()));
                    el.push_attribute(("w:lineRule", "auto"));
                }
            }
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    let borders = &properties.borders;
    if borders.top.is_some()
        || borders.bottom.is_some()
        || borders.start.is_some()
        || borders.end.is_some()
        || borders.between.is_some()
        || borders.bar.is_some()
    {
        w.write_event(Event::Start(start("w:pBdr"))).map_err(pkg)?;
        for (edge, name) in [
            (&borders.top, "w:top"),
            (&borders.start, "w:start"),
            (&borders.bottom, "w:bottom"),
            (&borders.end, "w:end"),
            (&borders.between, "w:between"),
            (&borders.bar, "w:bar"),
        ] {
            if let Some(edge) = edge {
                write_border_edge(w, name, edge)?;
            }
        }
        w.write_event(Event::End(BytesEnd::new("w:pBdr")))
            .map_err(pkg)?;
    }
    write_shading(w, &properties.shading)?;
    if !properties.tabs.is_empty() {
        w.write_event(Event::Start(start("w:tabs"))).map_err(pkg)?;
        for tab in &properties.tabs {
            let mut el = start("w:tab");
            el.push_attribute(("w:val", tab_alignment_token(tab.alignment)));
            el.push_attribute(("w:pos", tab.position_twips.to_string().as_str()));
            if let Some(leader) = tab.leader {
                el.push_attribute(("w:leader", tab_leader_token(leader)));
            }
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new("w:tabs")))
            .map_err(pkg)?;
    }
    if let Some(direction) = properties.text_direction {
        let mut el = start("w:textDirection");
        el.push_attribute((
            "w:val",
            match direction {
                TextDirection::LrTb => "lrTb",
                TextDirection::TbRl => "tbRl",
                TextDirection::BtLr => "btLr",
            },
        ));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(revision) = &properties.mark_revision {
        w.write_event(Event::Start(start("w:rPr"))).map_err(pkg)?;
        let element = match revision.kind {
            MarkRevisionKind::Insertion => "w:ins",
            MarkRevisionKind::Deletion => "w:del",
        };
        let mut el = start(element);
        if let Some(author) = &revision.author {
            el.push_attribute(("w:author", author.as_str()));
        }
        if let Some(date) = &revision.date {
            el.push_attribute(("w:date", date.as_str()));
        }
        if let Some(id) = &revision.revision_id {
            el.push_attribute(("w:id", id.as_str()));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
        if let Some(mark_run) = &properties.mark_run {
            write_run_property_children(w, mark_run)?;
        }
        w.write_event(Event::End(BytesEnd::new("w:rPr")))
            .map_err(pkg)?;
    } else if let Some(mark_run) = &properties.mark_run {
        if **mark_run == RunProperties::default() {
            w.write_event(Event::Empty(start("w:rPr"))).map_err(pkg)?;
        } else {
            write_run_properties(w, mark_run)?;
        }
    }
    if let Some(section) = section {
        write_section_properties(
            w,
            section,
            tokens.watermark_headers(section.id),
            tokens.form_protection(section.id),
        )?;
    }
    if let Some(change) = &properties.prop_change {
        let mut el = start("w:pPrChange");
        push_prop_change_attrs(&mut el, change);
        w.write_event(Event::Start(el)).map_err(pkg)?;
        if change.prior.as_ref() == &ParagraphProperties::default() {
            w.write_event(Event::Empty(start("w:pPr"))).map_err(pkg)?;
        } else {
            write_paragraph_properties(w, change.prior.as_ref(), None, tokens)?;
        }
        w.write_event(Event::End(BytesEnd::new("w:pPrChange")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:pPr")))
        .map_err(pkg)?;
    Ok(())
}

fn write_drop_cap_frame(
    w: &mut Writer<Cursor<Vec<u8>>>,
    frame: &DropCapFrame,
) -> Result<(), ExportError> {
    let mut el = start("w:framePr");
    el.push_attribute((
        "w:dropCap",
        match frame.mode {
            DropCapMode::Drop => "drop",
            DropCapMode::Margin => "margin",
        },
    ));
    el.push_attribute(("w:lines", frame.lines.to_string().as_str()));
    if let Some(wrap) = frame.wrap {
        el.push_attribute((
            "w:wrap",
            match wrap {
                FrameWrap::Around => "around",
                FrameWrap::NotBeside => "notBeside",
                FrameWrap::Auto => "auto",
                FrameWrap::None => "none",
            },
        ));
    }
    if let Some(anchor) = frame.horizontal_anchor {
        el.push_attribute((
            "w:hAnchor",
            match anchor {
                FrameHorizontalAnchor::Margin => "margin",
                FrameHorizontalAnchor::Page => "page",
                FrameHorizontalAnchor::Text => "text",
            },
        ));
    }
    if let Some(anchor) = frame.vertical_anchor {
        el.push_attribute((
            "w:vAnchor",
            match anchor {
                FrameVerticalAnchor::Margin => "margin",
                FrameVerticalAnchor::Page => "page",
                FrameVerticalAnchor::Text => "text",
            },
        ));
    }
    if let Some(alignment) = frame.horizontal_alignment {
        el.push_attribute((
            "w:xAlign",
            match alignment {
                FrameHorizontalAlignment::Center => "center",
                FrameHorizontalAlignment::Inside => "inside",
                FrameHorizontalAlignment::Left => "left",
                FrameHorizontalAlignment::Outside => "outside",
                FrameHorizontalAlignment::Right => "right",
            },
        ));
    }
    if let Some(alignment) = frame.vertical_alignment {
        el.push_attribute((
            "w:yAlign",
            match alignment {
                FrameVerticalAlignment::Bottom => "bottom",
                FrameVerticalAlignment::Center => "center",
                FrameVerticalAlignment::Inline => "inline",
                FrameVerticalAlignment::Inside => "inside",
                FrameVerticalAlignment::Outside => "outside",
                FrameVerticalAlignment::Top => "top",
            },
        ));
    }
    if let Some(position) = frame.horizontal_position_twips {
        el.push_attribute(("w:x", position.to_string().as_str()));
    }
    if let Some(position) = frame.vertical_position_twips {
        el.push_attribute(("w:y", position.to_string().as_str()));
    }
    if let Some(space) = frame.horizontal_space_twips {
        el.push_attribute(("w:hSpace", space.to_string().as_str()));
    }
    if let Some(space) = frame.vertical_space_twips {
        el.push_attribute(("w:vSpace", space.to_string().as_str()));
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

type EmbeddedRelEntry = (String, String, String, String);

fn collect_block_media(block: &BlockNode, out: &mut BTreeSet<MediaId>) {
    match block {
        BlockNode::Paragraph(paragraph) => {
            for inline in &paragraph.inlines {
                collect_inline_media(inline, out);
            }
        }
        BlockNode::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for block in &cell.blocks {
                        collect_block_media(block, out);
                    }
                }
            }
        }
        BlockNode::Sdt(sdt) => {
            for block in &sdt.blocks {
                collect_block_media(block, out);
            }
        }
        BlockNode::AltChunk(_) => {}
    }
}

fn collect_inline_media(inline: &InlineNode, out: &mut BTreeSet<MediaId>) {
    match inline {
        InlineNode::Drawing(drawing) => {
            out.insert(drawing.media);
        }
        InlineNode::AnchoredDrawing(drawing) => {
            out.insert(drawing.media);
        }
        InlineNode::Group(group) => collect_group_media(group, out),
        InlineNode::EmbeddedObject(object) => {
            if let Some(preview) = object.preview {
                out.insert(preview);
            }
        }
        InlineNode::Hyperlink(link) => {
            for child in &link.inlines {
                collect_inline_media(child, out);
            }
        }
        InlineNode::Field(field) => {
            for child in &field.inlines {
                collect_inline_media(child, out);
            }
        }
        InlineNode::Revision(revision) => {
            for child in &revision.inlines {
                collect_inline_media(child, out);
            }
        }
        InlineNode::Sdt(sdt) => {
            for child in &sdt.inlines {
                collect_inline_media(child, out);
            }
        }
        InlineNode::TextBox(text_box) => {
            for block in &text_box.blocks {
                collect_block_media(block, out);
            }
        }
        _ => {}
    }
}

fn collect_group_media(group: &WordprocessingGroup, out: &mut BTreeSet<MediaId>) {
    for child in &group.children {
        match child {
            GroupChild::Picture(picture) => {
                out.insert(picture.media);
            }
            GroupChild::TextBox(text_box) => {
                for block in &text_box.blocks {
                    collect_block_media(block, out);
                }
            }
            GroupChild::Group(nested) => collect_group_media(nested, out),
            GroupChild::Shape(_) => {}
        }
    }
}

fn part_media(
    blocks: &[BlockNode],
    media: &DefinitionMap<MediaId, MediaReference>,
) -> Vec<MediaRel> {
    let mut ids = BTreeSet::new();
    for block in blocks {
        collect_block_media(block, &mut ids);
    }
    ids.into_iter()
        .filter_map(|id| media.get(&id))
        .map(|reference| {
            (
                reference.relationship_id.clone(),
                word_relative_target(&reference.part_name),
            )
        })
        .collect()
}

fn collect_embedded_rels<'a>(
    block_lists: impl IntoIterator<Item = &'a [BlockNode]>,
    available: &BTreeSet<String>,
    reporter: &mut Reporter,
) -> Vec<EmbeddedRelEntry> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for blocks in block_lists {
        for block in blocks {
            collect_block_embedded_rels(block, &mut out, &mut seen);
        }
    }
    out.retain(|(_, _, _, part_name)| {
        if available.contains(part_name) {
            return true;
        }
        reporter.record_part(
            "docx.export.embedded_object.missing_part",
            part_name,
            Disposition::OmittedNotRetained,
        );
        false
    });
    out
}

fn collect_block_embedded_rels(
    block: &BlockNode,
    out: &mut Vec<EmbeddedRelEntry>,
    seen: &mut BTreeSet<String>,
) {
    match block {
        BlockNode::Paragraph(paragraph) => {
            for inline in &paragraph.inlines {
                collect_inline_embedded_rels(inline, out, seen);
            }
        }
        BlockNode::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for block in &cell.blocks {
                        collect_block_embedded_rels(block, out, seen);
                    }
                }
            }
        }
        BlockNode::Sdt(sdt) => {
            for block in &sdt.blocks {
                collect_block_embedded_rels(block, out, seen);
            }
        }
        BlockNode::AltChunk(chunk) => push_embedded_part(&chunk.part, out, seen),
    }
}

fn collect_inline_embedded_rels(
    inline: &InlineNode,
    out: &mut Vec<EmbeddedRelEntry>,
    seen: &mut BTreeSet<String>,
) {
    match inline {
        InlineNode::EmbeddedObject(object) => {
            push_embedded_part(&object.part, out, seen);
            for part in &object.extra_parts {
                push_embedded_part(part, out, seen);
            }
        }
        InlineNode::Hyperlink(link) => {
            for child in &link.inlines {
                collect_inline_embedded_rels(child, out, seen);
            }
        }
        InlineNode::Field(field) => {
            for child in &field.inlines {
                collect_inline_embedded_rels(child, out, seen);
            }
        }
        InlineNode::Revision(revision) => {
            for child in &revision.inlines {
                collect_inline_embedded_rels(child, out, seen);
            }
        }
        InlineNode::Sdt(sdt) => {
            for child in &sdt.inlines {
                collect_inline_embedded_rels(child, out, seen);
            }
        }
        InlineNode::TextBox(text_box) => {
            for block in &text_box.blocks {
                collect_block_embedded_rels(block, out, seen);
            }
        }
        InlineNode::Group(group) => collect_group_embedded_rels(group, out, seen),
        _ => {}
    }
}

fn collect_group_embedded_rels(
    group: &WordprocessingGroup,
    out: &mut Vec<EmbeddedRelEntry>,
    seen: &mut BTreeSet<String>,
) {
    for child in &group.children {
        match child {
            GroupChild::TextBox(text_box) => {
                for block in &text_box.blocks {
                    collect_block_embedded_rels(block, out, seen);
                }
            }
            GroupChild::Group(nested) => collect_group_embedded_rels(nested, out, seen),
            GroupChild::Picture(_) | GroupChild::Shape(_) => {}
        }
    }
}

fn push_embedded_part(
    part: &EmbeddedPart,
    out: &mut Vec<EmbeddedRelEntry>,
    seen: &mut BTreeSet<String>,
) {
    if seen.insert(part.relationship_id.clone()) {
        out.push((
            part.relationship_id.clone(),
            part.relationship_type.clone(),
            word_relative_target(&part.part_name),
            part.part_name.clone(),
        ));
    }
}

#[inline(never)]
fn write_inlines(
    w: &mut Writer<Cursor<Vec<u8>>>,
    inlines: &[InlineNode],
    ctx: &mut Ctx,
    in_deletion: bool,
) -> Result<(), ExportError> {
    let mut index = 0;
    while index < inlines.len() {
        let rest = &inlines[index..];
        if let Some((entry, blocks)) = LegacyVmlWrites::writable(ctx.defs, ctx.media, rest) {
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            for (piece, text) in entry
                .source
                .iter()
                .zip(blocks.iter().map(Some).chain(std::iter::once(None)))
            {
                w.get_mut().write_all(piece.as_bytes()).map_err(pkg)?;
                for block in text.into_iter().flat_map(|blocks| blocks.iter()) {
                    write_block(w, block, ctx)?;
                }
            }
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
            ctx.legacy.mark_written(rest[0].id());
            index += entry.members.len();
            continue;
        }
        ctx.legacy.note_projection(rest[0].id());
        write_inline(w, &rest[0], ctx, in_deletion)?;
        index += 1;
    }
    Ok(())
}

fn write_inline(
    w: &mut Writer<Cursor<Vec<u8>>>,
    inline: &InlineNode,
    ctx: &mut Ctx,
    in_deletion: bool,
) -> Result<(), ExportError> {
    match inline {
        InlineNode::Run(run) => {
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            write_run_properties(w, &run.properties)?;
            let tag = if in_deletion { "w:delText" } else { "w:t" };
            let text = strip_xml_forbidden(&run.text);
            for (index, piece) in text.split('\t').enumerate() {
                if index > 0 {
                    w.write_event(Event::Empty(start("w:tab"))).map_err(pkg)?;
                }
                if piece.is_empty() && !text.is_empty() {
                    continue;
                }
                let mut t = start(tag);
                t.push_attribute(("xml:space", "preserve"));
                w.write_event(Event::Start(t)).map_err(pkg)?;
                w.write_event(Event::Text(BytesText::new(piece)))
                    .map_err(pkg)?;
                w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
            }
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
        InlineNode::Tab(_) => {
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            w.write_event(Event::Empty(start("w:tab"))).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
        InlineNode::Break(node) => {
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            let mut br = start("w:br");
            br.push_attribute(("w:type", break_token(node.kind)));
            w.write_event(Event::Empty(br)).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
        InlineNode::Hyperlink(link) => {
            let mut el = start("w:hyperlink");
            match &link.target {
                HyperlinkTarget::External(ext) => {
                    let rid = ctx.rels.hyperlink(&ext.url);
                    el.push_attribute(("r:id", rid.as_str()));
                    if let Some(anchor) = &ext.anchor {
                        el.push_attribute(("w:anchor", anchor.as_str()));
                    }
                    if let Some(tip) = &link.tooltip {
                        el.push_attribute(("w:tooltip", tip.as_str()));
                    }
                }
                HyperlinkTarget::Internal(int) => {
                    el.push_attribute(("w:anchor", int.anchor.as_str()));
                    if let Some(tip) = &link.tooltip {
                        el.push_attribute(("w:tooltip", tip.as_str()));
                    }
                }
            }
            if link.history {
                el.push_attribute(("w:history", "1"));
            }
            w.write_event(Event::Start(el)).map_err(pkg)?;
            write_inlines(w, &link.inlines, ctx, in_deletion)?;
            w.write_event(Event::End(BytesEnd::new("w:hyperlink")))
                .map_err(pkg)?;
        }
        InlineNode::Field(field) => {
            write_field_prologue(w, &field.instruction, field.update, field.form.as_ref())?;
            write_inlines(w, &field.inlines, ctx, in_deletion)?;
            write_field_epilogue(w)?;
        }
        InlineNode::Revision(revision) => {
            let (name, deleted) = match revision.kind {
                RevisionKind::Insertion => ("w:ins", in_deletion),
                RevisionKind::Deletion => ("w:del", true),
                RevisionKind::MoveFrom => ("w:moveFrom", true),
                RevisionKind::MoveTo => ("w:moveTo", in_deletion),
            };
            let mut el = start(name);
            if let Some(author) = &revision.author {
                el.push_attribute(("w:author", author.as_str()));
            }
            if let Some(date) = &revision.date {
                el.push_attribute(("w:date", date.as_str()));
            }
            if let Some(id) = &revision.revision_id {
                el.push_attribute(("w:id", id.as_str()));
            }
            w.write_event(Event::Start(el)).map_err(pkg)?;
            write_inlines(w, &revision.inlines, ctx, deleted)?;
            w.write_event(Event::End(BytesEnd::new(name)))
                .map_err(pkg)?;
        }
        InlineNode::BookmarkStart(marker) => {
            if let Some(bookmark) = ctx.defs.bookmarks.get(&marker.bookmark) {
                let id = ctx.tokens.bookmark(marker.bookmark);
                let mut el = start("w:bookmarkStart");
                el.push_attribute(("w:id", id.as_str()));
                el.push_attribute(("w:name", bookmark.name.as_str()));
                w.write_event(Event::Empty(el)).map_err(pkg)?;
            }
        }
        InlineNode::BookmarkEnd(marker) => {
            let id = ctx.tokens.bookmark(marker.bookmark);
            let mut el = start("w:bookmarkEnd");
            el.push_attribute(("w:id", id.as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        InlineNode::FieldRangeStart(marker) => {
            if let Some(range) = ctx.defs.field_ranges.get(&marker.field) {
                write_field_prologue(w, &range.instruction, range.update, None)?;
            }
        }
        InlineNode::FieldRangeEnd(_) => write_field_epilogue(w)?,
        InlineNode::MoveRangeStart(marker) => {
            let element = match marker.kind {
                MoveKind::From => "w:moveFromRangeStart",
                MoveKind::To => "w:moveToRangeStart",
            };
            let mut el = start(element);
            el.push_attribute(("w:id", marker.move_id.as_str()));
            el.push_attribute(("w:name", marker.name.as_str()));
            if let Some(author) = &marker.author {
                el.push_attribute(("w:author", author.as_str()));
            }
            if let Some(date) = &marker.date {
                el.push_attribute(("w:date", date.as_str()));
            }
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        InlineNode::MoveRangeEnd(marker) => {
            let element = match marker.kind {
                MoveKind::From => "w:moveFromRangeEnd",
                MoveKind::To => "w:moveToRangeEnd",
            };
            let mut el = start(element);
            el.push_attribute(("w:id", marker.move_id.as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        InlineNode::Sdt(sdt) => {
            w.write_event(Event::Start(start("w:sdt"))).map_err(pkg)?;
            write_sdt_properties(w, &sdt.properties)?;
            w.write_event(Event::Start(start("w:sdtContent")))
                .map_err(pkg)?;
            write_inlines(w, &sdt.inlines, ctx, in_deletion)?;
            w.write_event(Event::End(BytesEnd::new("w:sdtContent")))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:sdt")))
                .map_err(pkg)?;
        }
        InlineNode::NoteReference(note_ref) => {
            let element = match note_ref.kind {
                NoteKind::Footnote => "w:footnoteReference",
                NoteKind::Endnote => "w:endnoteReference",
            };
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            let mut el = start(element);
            el.push_attribute(("w:id", ctx.tokens.note(note_ref.note).as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
        InlineNode::NoteNumberMark(mark) => {
            let element = match mark.kind {
                NoteKind::Footnote => "w:footnoteRef",
                NoteKind::Endnote => "w:endnoteRef",
            };
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            write_run_properties(w, &mark.properties)?;
            w.write_event(Event::Empty(start(element))).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
        InlineNode::CommentReference(comment_ref) => {
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            let mut el = start("w:commentReference");
            el.push_attribute(("w:id", ctx.tokens.comment(comment_ref.comment).as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
        InlineNode::CommentRangeStart(marker) => {
            let mut el = start("w:commentRangeStart");
            el.push_attribute(("w:id", ctx.tokens.comment(marker.comment).as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        InlineNode::CommentRangeEnd(marker) => {
            let mut el = start("w:commentRangeEnd");
            el.push_attribute(("w:id", ctx.tokens.comment(marker.comment).as_str()));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        InlineNode::Drawing(drawing) => {
            let Some(reference) = ctx.media.get(&drawing.media) else {
                return Ok(());
            };
            let embed = reference.relationship_id.clone();
            let hlink = drawing_hlink(&mut ctx.rels, drawing.hyperlink.as_ref());
            write_drawing(
                w,
                &embed,
                drawing.extent.as_ref(),
                drawing.descr.as_deref(),
                ObjectLabel::frame(
                    ctx.defs,
                    ctx.doc_pr_ids,
                    drawing.id,
                    ObjectName::GENERIC_PICTURE,
                ),
                PictureAppearance {
                    crop: drawing.crop.as_ref(),
                    opacity: drawing.opacity,
                    border: drawing.border,
                    hlink: hlink
                        .as_ref()
                        .map(|(id, tip)| (id.as_str(), tip.as_deref())),
                },
                Xfrm2D {
                    rotation: drawing.rotation,
                    flip_h: drawing.flip_h,
                    flip_v: drawing.flip_v,
                },
            )?;
        }
        InlineNode::AnchoredDrawing(drawing) => {
            let Some(reference) = ctx.media.get(&drawing.media) else {
                return Ok(());
            };
            let embed = reference.relationship_id.clone();
            let hlink = drawing_hlink(&mut ctx.rels, drawing.hyperlink.as_ref());
            write_anchored_drawing(
                w,
                &embed,
                drawing,
                hlink
                    .as_ref()
                    .map(|(id, tip)| (id.as_str(), tip.as_deref())),
                ObjectLabel::frame(
                    ctx.defs,
                    ctx.doc_pr_ids,
                    drawing.id,
                    ObjectName::GENERIC_PICTURE,
                ),
            )?;
        }
        InlineNode::EmbeddedObject(object) => {
            write_embedded_object(w, object, ctx)?;
        }
        InlineNode::TextBox(text_box) => {
            write_text_box(w, text_box, ctx)?;
        }
        InlineNode::Group(group) => {
            write_group(w, group, ctx)?;
        }
        InlineNode::Math(math) => {
            w.get_mut().write_all(math.omml.as_bytes()).map_err(pkg)?;
        }
        InlineNode::Symbol(symbol) => {
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            write_run_properties(w, &symbol.properties)?;
            let char = format!("{:04X}", symbol.char);
            let mut sym = start("w:sym");
            sym.push_attribute(("w:font", symbol.font.as_str()));
            sym.push_attribute(("w:char", char.as_str()));
            w.write_event(Event::Empty(sym)).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
        InlineNode::HorizontalRule(rule) => {
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            w.write_event(Event::Start(start("w:pict"))).map_err(pkg)?;
            let mut rect = start("v:rect");
            let thickness_pt = rule.thickness_emu as f64 / 12700.0;
            rect.push_attribute(("style", format!("width:0;height:{thickness_pt}pt").as_str()));
            rect.push_attribute(("o:hr", "t"));
            rect.push_attribute(("o:hrstd", "t"));
            rect.push_attribute((
                "o:hralign",
                match rule.align {
                    HorizontalRuleAlign::Left => "left",
                    HorizontalRuleAlign::Center => "center",
                    HorizontalRuleAlign::Right => "right",
                },
            ));
            if rule.width_permille < 1000 {
                rect.push_attribute(("o:hrpct", rule.width_permille.to_string().as_str()));
            }
            let fillcolor = format!(
                "#{:02X}{:02X}{:02X}",
                rule.color.r, rule.color.g, rule.color.b
            );
            rect.push_attribute(("fillcolor", fillcolor.as_str()));
            rect.push_attribute(("stroked", "f"));
            w.write_event(Event::Empty(rect)).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:pict")))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
        InlineNode::NoBreakHyphen(_) => {
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            w.write_event(Event::Empty(start("w:noBreakHyphen")))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
        InlineNode::SoftHyphen(_) => {
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            w.write_event(Event::Empty(start("w:softHyphen")))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
        InlineNode::PositionalTab(tab) => {
            w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
            let mut ptab = start("w:ptab");
            ptab.push_attribute((
                "w:alignment",
                match tab.alignment {
                    PositionalTabAlignment::Left => "left",
                    PositionalTabAlignment::Center => "center",
                    PositionalTabAlignment::Right => "right",
                },
            ));
            ptab.push_attribute((
                "w:relativeTo",
                match tab.relative_to {
                    PositionalTabRelativeTo::Margin => "margin",
                    PositionalTabRelativeTo::Indent => "indent",
                },
            ));
            ptab.push_attribute((
                "w:leader",
                match tab.leader {
                    PositionalTabLeader::None => "none",
                    PositionalTabLeader::Dot => "dot",
                    PositionalTabLeader::Hyphen => "hyphen",
                    PositionalTabLeader::Underscore => "underscore",
                    PositionalTabLeader::MiddleDot => "middleDot",
                },
            ));
            w.write_event(Event::Empty(ptab)).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("w:r")))
                .map_err(pkg)?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct ObjectLabel<'a> {
    name: &'a str,
    title: Option<&'a str>,
    inner_name: Option<&'a str>,
    inner_title: Option<&'a str>,
    locks: ObjectLocks,
    doc_pr_id: u32,
}

impl<'a> ObjectLabel<'a> {
    fn of(defs: &'a Definitions, id: NodeId, fallback: &'a str) -> Self {
        let entry = defs.object_names.get(&id);
        Self {
            name: entry
                .and_then(|entry| entry.name.as_deref())
                .unwrap_or(fallback),
            title: entry.and_then(|entry| entry.title.as_deref()),
            inner_name: entry.and_then(|entry| entry.inner_name.as_deref()),
            inner_title: entry.and_then(|entry| entry.inner_title.as_deref()),
            locks: entry.map(|entry| entry.locks).unwrap_or_default(),
            doc_pr_id: 0,
        }
    }

    fn frame(defs: &'a Definitions, ids: &DocPrIds, id: NodeId, fallback: &'a str) -> Self {
        Self {
            doc_pr_id: ids.next(),
            ..Self::of(defs, id, fallback)
        }
    }

    fn push_doc_pr_id(self, element: &mut BytesStart<'_>) {
        element.push_attribute(("id", self.doc_pr_id.to_string().as_str()));
    }

    fn write_frame_locks(self, w: &mut Writer<Cursor<Vec<u8>>>) -> Result<(), ExportError> {
        let Some(locks) = lock_element(self.locks.frame, LockElement::Frame) else {
            return Ok(());
        };
        w.write_event(Event::Start(start("wp:cNvGraphicFramePr")))
            .map_err(pkg)?;
        w.write_event(Event::Empty(locks)).map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("wp:cNvGraphicFramePr")))
            .map_err(pkg)?;
        Ok(())
    }

    fn write_object_locks(
        self,
        w: &mut Writer<Cursor<Vec<u8>>>,
        wrapper: &str,
        kind: LockElement,
    ) -> Result<(), ExportError> {
        match lock_element(self.locks.object, kind) {
            Some(locks) => {
                w.write_event(Event::Start(start(wrapper))).map_err(pkg)?;
                w.write_event(Event::Empty(locks)).map_err(pkg)?;
                w.write_event(Event::End(BytesEnd::new(wrapper)))
                    .map_err(pkg)?;
            }
            None => w.write_event(Event::Empty(start(wrapper))).map_err(pkg)?,
        }
        Ok(())
    }

    fn push_name(self, element: &mut BytesStart<'_>) {
        element.push_attribute(("name", self.name));
    }

    fn push_title(self, element: &mut BytesStart<'_>) {
        if let Some(title) = self.title {
            element.push_attribute(("title", title));
        }
    }

    fn push_inner_name(self, element: &mut BytesStart<'_>) {
        element.push_attribute(("name", self.inner_name.unwrap_or(self.name)));
    }

    fn push_inner_title(self, element: &mut BytesStart<'_>) {
        if let Some(title) = self.inner_title {
            element.push_attribute(("title", title));
        }
    }
}

fn lock_element(flags: LockFlags, kind: LockElement) -> Option<BytesStart<'static>> {
    let mut element = start(kind.qualified_name());
    let mut any = false;
    for (name, on) in flags.attributes() {
        if on && kind.carries(name.as_bytes()) {
            element.push_attribute((name, "1"));
            any = true;
        }
    }
    any.then_some(element)
}

fn write_drawing(
    w: &mut Writer<Cursor<Vec<u8>>>,
    embed: &str,
    extent: Option<&Extent>,
    descr: Option<&str>,
    label: ObjectLabel<'_>,
    look: PictureAppearance<'_>,
    xfrm: Xfrm2D,
) -> Result<(), ExportError> {
    let (cx, cy) = extent.map_or((0, 0), |extent| (extent.width_emu, extent.height_emu));
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    w.write_event(Event::Start(start("w:drawing")))
        .map_err(pkg)?;
    let mut inline = start("wp:inline");
    for name in ["distT", "distB", "distL", "distR"] {
        inline.push_attribute((name, "0"));
    }
    w.write_event(Event::Start(inline)).map_err(pkg)?;
    let mut el = start("wp:extent");
    el.push_attribute(("cx", cx.to_string().as_str()));
    el.push_attribute(("cy", cy.to_string().as_str()));
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    let mut doc_pr = start("wp:docPr");
    label.push_doc_pr_id(&mut doc_pr);
    label.push_name(&mut doc_pr);
    if let Some(descr) = descr {
        doc_pr.push_attribute(("descr", descr));
    }
    label.push_title(&mut doc_pr);
    w.write_event(Event::Empty(doc_pr)).map_err(pkg)?;
    label.write_frame_locks(w)?;
    write_pic_graphic(w, embed, cx, cy, label, look, xfrm)?;
    w.write_event(Event::End(BytesEnd::new("wp:inline")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:drawing")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    Ok(())
}

fn write_src_rect(
    w: &mut Writer<Cursor<Vec<u8>>>,
    crop: Option<&CropRect>,
) -> Result<(), ExportError> {
    let Some(crop) = crop.filter(|crop| !crop.is_identity()) else {
        return Ok(());
    };
    let mut el = start("a:srcRect");
    for (name, value) in [
        ("l", crop.left),
        ("t", crop.top),
        ("r", crop.right),
        ("b", crop.bottom),
    ] {
        if value != 0 {
            el.push_attribute((name, value.to_string().as_str()));
        }
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

#[derive(Clone, Copy, Debug, Default)]
struct PictureAppearance<'a> {
    crop: Option<&'a CropRect>,
    opacity: Option<u32>,
    border: Option<ShapeStroke>,
    hlink: Option<(&'a str, Option<&'a str>)>,
}

fn write_hlink_click(
    w: &mut Writer<Cursor<Vec<u8>>>,
    hlink: Option<(&str, Option<&str>)>,
) -> Result<(), ExportError> {
    let Some((id, tooltip)) = hlink else {
        return Ok(());
    };
    let mut el = start("a:hlinkClick");
    el.push_attribute(("r:id", id));
    if let Some(tooltip) = tooltip {
        el.push_attribute(("tooltip", tooltip));
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn drawing_hlink(
    rels: &mut RelBuilder,
    link: Option<&DrawingHyperlink>,
) -> Option<(String, Option<String>)> {
    let link = link?;
    let target = match &link.target {
        HyperlinkTarget::External(external) => external.url.clone(),
        HyperlinkTarget::Internal(internal) => format!("#{}", internal.anchor),
    };
    Some((rels.hyperlink(&target), link.tooltip.clone()))
}

fn write_alpha_mod_fix(
    w: &mut Writer<Cursor<Vec<u8>>>,
    opacity: Option<u32>,
) -> Result<(), ExportError> {
    let Some(amount) = opacity.filter(|amount| *amount < OPACITY_FULL) else {
        return Ok(());
    };
    let mut el = start("a:alphaModFix");
    el.push_attribute(("amt", amount.to_string().as_str()));
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn write_pic_graphic(
    w: &mut Writer<Cursor<Vec<u8>>>,
    embed: &str,
    cx: i64,
    cy: i64,
    label: ObjectLabel<'_>,
    look: PictureAppearance<'_>,
    xfrm: Xfrm2D,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("a:graphic")))
        .map_err(pkg)?;
    let mut graphic_data = start("a:graphicData");
    graphic_data.push_attribute(("uri", PIC_NS));
    w.write_event(Event::Start(graphic_data)).map_err(pkg)?;
    w.write_event(Event::Start(start("pic:pic"))).map_err(pkg)?;
    w.write_event(Event::Start(start("pic:nvPicPr")))
        .map_err(pkg)?;
    let mut c_nv_pr = start("pic:cNvPr");
    c_nv_pr.push_attribute(("id", "1"));
    label.push_inner_name(&mut c_nv_pr);
    label.push_inner_title(&mut c_nv_pr);
    match look.hlink {
        Some(_) => {
            w.write_event(Event::Start(c_nv_pr)).map_err(pkg)?;
            write_hlink_click(w, look.hlink)?;
            w.write_event(Event::End(BytesEnd::new("pic:cNvPr")))
                .map_err(pkg)?;
        }
        None => w.write_event(Event::Empty(c_nv_pr)).map_err(pkg)?,
    }
    label.write_object_locks(w, "pic:cNvPicPr", LockElement::Picture)?;
    w.write_event(Event::End(BytesEnd::new("pic:nvPicPr")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("pic:blipFill")))
        .map_err(pkg)?;
    let mut blip = start("a:blip");
    blip.push_attribute(("r:embed", embed));
    if look.opacity.is_some_and(|amount| amount < OPACITY_FULL) {
        w.write_event(Event::Start(blip)).map_err(pkg)?;
        write_alpha_mod_fix(w, look.opacity)?;
        w.write_event(Event::End(BytesEnd::new("a:blip")))
            .map_err(pkg)?;
    } else {
        w.write_event(Event::Empty(blip)).map_err(pkg)?;
    }
    write_src_rect(w, look.crop)?;
    w.write_event(Event::Start(start("a:stretch")))
        .map_err(pkg)?;
    w.write_event(Event::Empty(start("a:fillRect")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:stretch")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("pic:blipFill")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("pic:spPr")))
        .map_err(pkg)?;
    w.write_event(Event::Start(xfrm_start(
        xfrm.rotation,
        xfrm.flip_h,
        xfrm.flip_v,
    )))
    .map_err(pkg)?;
    let mut off = start("a:off");
    off.push_attribute(("x", "0"));
    off.push_attribute(("y", "0"));
    w.write_event(Event::Empty(off)).map_err(pkg)?;
    let mut ext = start("a:ext");
    ext.push_attribute(("cx", cx.to_string().as_str()));
    ext.push_attribute(("cy", cy.to_string().as_str()));
    w.write_event(Event::Empty(ext)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:xfrm")))
        .map_err(pkg)?;
    let mut geom = start("a:prstGeom");
    geom.push_attribute(("prst", "rect"));
    w.write_event(Event::Start(geom)).map_err(pkg)?;
    w.write_event(Event::Empty(start("a:avLst"))).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:prstGeom")))
        .map_err(pkg)?;
    if look.border.is_some() {
        write_outline(w, look.border)?;
    }
    w.write_event(Event::End(BytesEnd::new("pic:spPr")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("pic:pic")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:graphicData")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:graphic")))
        .map_err(pkg)?;
    Ok(())
}

fn write_anchored_drawing(
    w: &mut Writer<Cursor<Vec<u8>>>,
    embed: &str,
    drawing: &AnchoredDrawing,
    hlink: Option<(&str, Option<&str>)>,
    label: ObjectLabel<'_>,
) -> Result<(), ExportError> {
    let anchor = &drawing.anchor;
    let (cx, cy) = (drawing.extent.width_emu, drawing.extent.height_emu);
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    w.write_event(Event::Start(start("w:drawing")))
        .map_err(pkg)?;
    let mut el = start("wp:anchor");
    let dist_t = anchor.wrap_distances.top_emu.to_string();
    let dist_b = anchor.wrap_distances.bottom_emu.to_string();
    let dist_l = anchor.wrap_distances.start_emu.to_string();
    let dist_r = anchor.wrap_distances.end_emu.to_string();
    el.push_attribute(("distT", dist_t.as_str()));
    el.push_attribute(("distB", dist_b.as_str()));
    el.push_attribute(("distL", dist_l.as_str()));
    el.push_attribute(("distR", dist_r.as_str()));
    el.push_attribute(("simplePos", "0"));
    push_relative_height(&mut el, drawing.relative_height);
    el.push_attribute(("behindDoc", if anchor.behind_doc { "1" } else { "0" }));
    el.push_attribute(("locked", "0"));
    el.push_attribute(("layoutInCell", "1"));
    push_allow_overlap(&mut el, anchor.allow_overlap);
    w.write_event(Event::Start(el)).map_err(pkg)?;
    let mut simple_pos = start("wp:simplePos");
    simple_pos.push_attribute(("x", "0"));
    simple_pos.push_attribute(("y", "0"));
    w.write_event(Event::Empty(simple_pos)).map_err(pkg)?;
    write_position_h(w, &anchor.horizontal)?;
    write_position_v(w, &anchor.vertical)?;
    let mut extent = start("wp:extent");
    extent.push_attribute(("cx", cx.to_string().as_str()));
    extent.push_attribute(("cy", cy.to_string().as_str()));
    w.write_event(Event::Empty(extent)).map_err(pkg)?;
    write_wrap(
        w,
        anchor.wrap,
        anchor.wrap_text,
        anchor.wrap_polygon.as_deref(),
    )?;
    let mut doc_pr = start("wp:docPr");
    label.push_doc_pr_id(&mut doc_pr);
    label.push_name(&mut doc_pr);
    if let Some(descr) = &drawing.descr {
        doc_pr.push_attribute(("descr", descr.as_str()));
    }
    label.push_title(&mut doc_pr);
    w.write_event(Event::Empty(doc_pr)).map_err(pkg)?;
    label.write_frame_locks(w)?;
    write_pic_graphic(
        w,
        embed,
        cx,
        cy,
        label,
        PictureAppearance {
            crop: drawing.crop.as_ref(),
            opacity: drawing.opacity,
            border: drawing.border,
            hlink,
        },
        Xfrm2D {
            rotation: drawing.rotation,
            flip_h: drawing.flip_h,
            flip_v: drawing.flip_v,
        },
    )?;
    w.write_event(Event::End(BytesEnd::new("wp:anchor")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:drawing")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    Ok(())
}

fn write_group(
    w: &mut Writer<Cursor<Vec<u8>>>,
    group: &WordprocessingGroup,
    ctx: &mut Ctx,
) -> Result<(), ExportError> {
    let anchor = group.anchor.as_ref();
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    w.write_event(Event::Start(start("w:drawing")))
        .map_err(pkg)?;
    let mut el = start("wp:anchor");
    let dist_t = anchor
        .map_or(0, |anchor| anchor.wrap_distances.top_emu)
        .to_string();
    let dist_b = anchor
        .map_or(0, |anchor| anchor.wrap_distances.bottom_emu)
        .to_string();
    let dist_l = anchor
        .map_or(0, |anchor| anchor.wrap_distances.start_emu)
        .to_string();
    let dist_r = anchor
        .map_or(0, |anchor| anchor.wrap_distances.end_emu)
        .to_string();
    el.push_attribute(("distT", dist_t.as_str()));
    el.push_attribute(("distB", dist_b.as_str()));
    el.push_attribute(("distL", dist_l.as_str()));
    el.push_attribute(("distR", dist_r.as_str()));
    el.push_attribute(("simplePos", "0"));
    push_relative_height(&mut el, group.relative_height);
    el.push_attribute((
        "behindDoc",
        if anchor.is_some_and(|a| a.behind_doc) {
            "1"
        } else {
            "0"
        },
    ));
    el.push_attribute(("locked", "0"));
    el.push_attribute(("layoutInCell", "1"));
    push_allow_overlap(&mut el, anchor.is_none_or(|a| a.allow_overlap));
    w.write_event(Event::Start(el)).map_err(pkg)?;
    let mut simple_pos = start("wp:simplePos");
    simple_pos.push_attribute(("x", "0"));
    simple_pos.push_attribute(("y", "0"));
    w.write_event(Event::Empty(simple_pos)).map_err(pkg)?;
    if let Some(anchor) = anchor {
        write_position_h(w, &anchor.horizontal)?;
        write_position_v(w, &anchor.vertical)?;
        write_wrap_after_extent(
            w,
            group,
            anchor.wrap,
            anchor.wrap_text,
            anchor.wrap_polygon.as_deref(),
            ObjectLabel::frame(
                ctx.defs,
                ctx.doc_pr_ids,
                group.id,
                ObjectName::GENERIC_GROUP,
            ),
        )?;
    } else {
        write_extent_only(w, group)?;
        write_wrap(w, WrapMode::None, None, None)?;
        write_group_body(w, group, ctx)?;
        close_group_drawing(w)?;
        return Ok(());
    }
    write_group_body(w, group, ctx)?;
    close_group_drawing(w)?;
    Ok(())
}

fn write_extent_only(
    w: &mut Writer<Cursor<Vec<u8>>>,
    group: &WordprocessingGroup,
) -> Result<(), ExportError> {
    let mut extent = start("wp:extent");
    extent.push_attribute(("cx", group.extent.width_emu.to_string().as_str()));
    extent.push_attribute(("cy", group.extent.height_emu.to_string().as_str()));
    w.write_event(Event::Empty(extent)).map_err(pkg)?;
    Ok(())
}

fn write_wrap_after_extent(
    w: &mut Writer<Cursor<Vec<u8>>>,
    group: &WordprocessingGroup,
    wrap: WrapMode,
    side: Option<WrapSide>,
    polygon: Option<&[PointEmu]>,
    label: ObjectLabel<'_>,
) -> Result<(), ExportError> {
    write_extent_only(w, group)?;
    write_wrap(w, wrap, side, polygon)?;
    let mut doc_pr = start("wp:docPr");
    label.push_doc_pr_id(&mut doc_pr);
    label.push_name(&mut doc_pr);
    label.push_title(&mut doc_pr);
    w.write_event(Event::Empty(doc_pr)).map_err(pkg)?;
    label.write_frame_locks(w)?;
    Ok(())
}

fn write_group_body(
    w: &mut Writer<Cursor<Vec<u8>>>,
    group: &WordprocessingGroup,
    ctx: &mut Ctx,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("a:graphic")))
        .map_err(pkg)?;
    let mut graphic_data = start("a:graphicData");
    graphic_data.push_attribute(("uri", WPG_NS));
    w.write_event(Event::Start(graphic_data)).map_err(pkg)?;
    write_wgp(w, group, "wpg:wgp", ctx)?;
    w.write_event(Event::End(BytesEnd::new("a:graphicData")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:graphic")))
        .map_err(pkg)?;
    Ok(())
}

fn write_wgp(
    w: &mut Writer<Cursor<Vec<u8>>>,
    group: &WordprocessingGroup,
    tag: &str,
    ctx: &mut Ctx,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start(tag))).map_err(pkg)?;
    let mut c_nv_pr = start("wpg:cNvPr");
    c_nv_pr.push_attribute(("id", "0"));
    let locks_label = ObjectLabel::of(ctx.defs, group.id, ObjectName::GENERIC_GROUP);
    if tag == "wpg:wgp" {
        let label = ObjectLabel::of(ctx.defs, group.id, ObjectName::GENERIC_GROUP);
        label.push_inner_name(&mut c_nv_pr);
        label.push_inner_title(&mut c_nv_pr);
    } else {
        let label = ObjectLabel::of(ctx.defs, group.id, ObjectName::GENERIC_CHILD_GROUP);
        label.push_name(&mut c_nv_pr);
        label.push_title(&mut c_nv_pr);
    }
    w.write_event(Event::Empty(c_nv_pr)).map_err(pkg)?;
    locks_label.write_object_locks(w, "wpg:cNvGrpSpPr", LockElement::Group)?;
    w.write_event(Event::Start(start("wpg:grpSpPr")))
        .map_err(pkg)?;
    write_group_xfrm(w, &group.transform)?;
    w.write_event(Event::End(BytesEnd::new("wpg:grpSpPr")))
        .map_err(pkg)?;
    for child in &group.children {
        match child {
            GroupChild::Picture(picture) => {
                let embed = ctx
                    .media
                    .get(&picture.media)
                    .map(|reference| reference.relationship_id.clone());
                if let Some(embed) = embed {
                    let hlink = drawing_hlink(&mut ctx.rels, picture.hyperlink.as_ref());
                    write_group_picture(
                        w,
                        &embed,
                        ObjectLabel::of(ctx.defs, picture.id, ObjectName::GENERIC_PICTURE),
                        picture.offset,
                        picture.extent,
                        picture.descr.as_deref(),
                        PictureAppearance {
                            crop: picture.crop.as_ref(),
                            opacity: picture.opacity,
                            border: picture.border,
                            hlink: hlink
                                .as_ref()
                                .map(|(id, tip)| (id.as_str(), tip.as_deref())),
                        },
                        Xfrm2D {
                            rotation: picture.rotation,
                            flip_h: picture.flip_h,
                            flip_v: picture.flip_v,
                        },
                    )?;
                }
            }
            GroupChild::TextBox(text_box) => write_group_text_box(w, text_box, ctx)?,
            GroupChild::Shape(shape) => {
                let hlink = drawing_hlink(&mut ctx.rels, shape.hyperlink.as_ref());
                write_group_shape(
                    w,
                    shape,
                    hlink
                        .as_ref()
                        .map(|(id, tip)| (id.as_str(), tip.as_deref())),
                    ObjectLabel::of(ctx.defs, shape.id, ObjectName::GENERIC_SHAPE),
                    ctx.legacy,
                )?;
            }
            GroupChild::Group(nested) => write_wgp(w, nested, "wpg:grpSp", ctx)?,
        }
    }
    w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
    Ok(())
}

fn write_group_xfrm(
    w: &mut Writer<Cursor<Vec<u8>>>,
    transform: &GroupTransform,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(xfrm_start(
        transform.rotation,
        transform.flip_h,
        transform.flip_v,
    )))
    .map_err(pkg)?;
    write_point(w, "a:off", transform.offset)?;
    write_ext(w, "a:ext", transform.extent)?;
    write_point(w, "a:chOff", transform.child_offset)?;
    write_ext(w, "a:chExt", transform.child_extent)?;
    w.write_event(Event::End(BytesEnd::new("a:xfrm")))
        .map_err(pkg)?;
    Ok(())
}

fn write_point(
    w: &mut Writer<Cursor<Vec<u8>>>,
    tag: &str,
    point: PointEmu,
) -> Result<(), ExportError> {
    let mut el = start(tag);
    el.push_attribute(("x", point.x_emu.to_string().as_str()));
    el.push_attribute(("y", point.y_emu.to_string().as_str()));
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn write_ext(w: &mut Writer<Cursor<Vec<u8>>>, tag: &str, ext: Extent) -> Result<(), ExportError> {
    let mut el = start(tag);
    el.push_attribute(("cx", ext.width_emu.to_string().as_str()));
    el.push_attribute(("cy", ext.height_emu.to_string().as_str()));
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_group_picture(
    w: &mut Writer<Cursor<Vec<u8>>>,
    embed: &str,
    label: ObjectLabel<'_>,
    offset: PointEmu,
    extent: Extent,
    descr: Option<&str>,
    look: PictureAppearance<'_>,
    xfrm: Xfrm2D,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("pic:pic"))).map_err(pkg)?;
    w.write_event(Event::Start(start("pic:nvPicPr")))
        .map_err(pkg)?;
    let mut c_nv_pr = start("pic:cNvPr");
    c_nv_pr.push_attribute(("id", "1"));
    label.push_name(&mut c_nv_pr);
    if let Some(descr) = descr {
        c_nv_pr.push_attribute(("descr", descr));
    }
    match look.hlink {
        Some(_) => {
            w.write_event(Event::Start(c_nv_pr)).map_err(pkg)?;
            write_hlink_click(w, look.hlink)?;
            w.write_event(Event::End(BytesEnd::new("pic:cNvPr")))
                .map_err(pkg)?;
        }
        None => w.write_event(Event::Empty(c_nv_pr)).map_err(pkg)?,
    }
    label.write_object_locks(w, "pic:cNvPicPr", LockElement::Picture)?;
    w.write_event(Event::End(BytesEnd::new("pic:nvPicPr")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("pic:blipFill")))
        .map_err(pkg)?;
    let mut blip = start("a:blip");
    blip.push_attribute(("r:embed", embed));
    if look.opacity.is_some_and(|amount| amount < OPACITY_FULL) {
        w.write_event(Event::Start(blip)).map_err(pkg)?;
        write_alpha_mod_fix(w, look.opacity)?;
        w.write_event(Event::End(BytesEnd::new("a:blip")))
            .map_err(pkg)?;
    } else {
        w.write_event(Event::Empty(blip)).map_err(pkg)?;
    }
    write_src_rect(w, look.crop)?;
    w.write_event(Event::Start(start("a:stretch")))
        .map_err(pkg)?;
    w.write_event(Event::Empty(start("a:fillRect")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:stretch")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("pic:blipFill")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("pic:spPr")))
        .map_err(pkg)?;
    write_shape_xfrm(w, offset, extent, xfrm.rotation, xfrm.flip_h, xfrm.flip_v)?;
    write_prst_geom(w, "rect")?;
    if look.border.is_some() {
        write_outline(w, look.border)?;
    }
    w.write_event(Event::End(BytesEnd::new("pic:spPr")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("pic:pic")))
        .map_err(pkg)?;
    Ok(())
}

fn write_group_shape(
    w: &mut Writer<Cursor<Vec<u8>>>,
    shape: &GroupShape,
    hlink: Option<(&str, Option<&str>)>,
    label: ObjectLabel<'_>,
    legacy: &LegacyVmlWrites,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("wps:wsp"))).map_err(pkg)?;
    let mut c_nv_pr = start("wps:cNvPr");
    c_nv_pr.push_attribute(("id", "0"));
    label.push_name(&mut c_nv_pr);
    label.push_title(&mut c_nv_pr);
    match hlink {
        Some(_) => {
            w.write_event(Event::Start(c_nv_pr)).map_err(pkg)?;
            write_hlink_click(w, hlink)?;
            w.write_event(Event::End(BytesEnd::new("wps:cNvPr")))
                .map_err(pkg)?;
        }
        None => w.write_event(Event::Empty(c_nv_pr)).map_err(pkg)?,
    }
    label.write_object_locks(w, "wps:cNvSpPr", LockElement::Shape)?;
    w.write_event(Event::Start(start("wps:spPr")))
        .map_err(pkg)?;
    write_shape_xfrm(
        w,
        shape.offset,
        shape.extent,
        shape.rotation,
        shape.flip_h,
        shape.flip_v,
    )?;
    if let Some(path) = &shape.path {
        match path.to_non_zero() {
            Ok(rewound) => write_cust_geom(w, &rewound, &shape.adjustments)?,
            Err(_) => {
                legacy.note_fill_rule_loss();
                write_cust_geom(w, path, &shape.adjustments)?;
            }
        }
    } else {
        let preset = shape
            .preset
            .as_deref()
            .unwrap_or_else(|| geometry_prst(shape.geometry));
        write_prst_geom_with_adjustments(w, preset, &shape.adjustments)?;
    }
    if let Some(fill) = &shape.fill {
        write_fill(w, fill)?;
    }
    write_outline(w, shape.stroke)?;
    write_effect_list(w, shape.shadow.as_ref())?;
    w.write_event(Event::End(BytesEnd::new("wps:spPr")))
        .map_err(pkg)?;
    w.write_event(Event::Empty(start("wps:bodyPr")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("wps:wsp")))
        .map_err(pkg)?;
    Ok(())
}

fn write_group_text_box(
    w: &mut Writer<Cursor<Vec<u8>>>,
    text_box: &GroupTextBox,
    ctx: &mut Ctx,
) -> Result<(), ExportError> {
    let owned = drawing_hlink(&mut ctx.rels, text_box.hyperlink.as_ref());
    let hlink = owned
        .as_ref()
        .map(|(id, tip)| (id.as_str(), tip.as_deref()));
    w.write_event(Event::Start(start("wps:wsp"))).map_err(pkg)?;
    let mut c_nv_pr = start("wps:cNvPr");
    c_nv_pr.push_attribute(("id", "0"));
    let label = ObjectLabel::of(ctx.defs, text_box.id, ObjectName::GENERIC_CHILD_TEXT_BOX);
    label.push_name(&mut c_nv_pr);
    label.push_title(&mut c_nv_pr);
    match hlink {
        Some(_) => {
            w.write_event(Event::Start(c_nv_pr)).map_err(pkg)?;
            write_hlink_click(w, hlink)?;
            w.write_event(Event::End(BytesEnd::new("wps:cNvPr")))
                .map_err(pkg)?;
        }
        None => w.write_event(Event::Empty(c_nv_pr)).map_err(pkg)?,
    }
    label.write_object_locks(w, "wps:cNvSpPr", LockElement::Shape)?;
    w.write_event(Event::Start(start("wps:spPr")))
        .map_err(pkg)?;
    write_shape_xfrm(
        w,
        text_box.offset,
        text_box.extent,
        text_box.rotation,
        text_box.flip_h,
        text_box.flip_v,
    )?;
    let preset = text_box
        .preset
        .as_deref()
        .unwrap_or_else(|| geometry_prst(text_box.geometry));
    write_prst_geom_with_adjustments(w, preset, &text_box.adjustments)?;
    if let Some(fill) = &text_box.fill {
        write_fill(w, fill)?;
    } else {
        w.write_event(Event::Empty(start("a:noFill")))
            .map_err(pkg)?;
    }
    write_outline(w, text_box.border)?;
    write_effect_list(w, text_box.shadow.as_ref())?;
    w.write_event(Event::End(BytesEnd::new("wps:spPr")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("wps:txbx")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("w:txbxContent")))
        .map_err(pkg)?;
    for block in &text_box.blocks {
        write_block(w, block, ctx)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:txbxContent")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("wps:txbx")))
        .map_err(pkg)?;
    write_text_box_body_properties(w, &text_box.body_properties)?;
    w.write_event(Event::End(BytesEnd::new("wps:wsp")))
        .map_err(pkg)?;
    Ok(())
}

#[derive(Clone, Copy, Default)]
struct Xfrm2D {
    rotation: Option<i32>,
    flip_h: bool,
    flip_v: bool,
}

fn xfrm_start(rotation: Option<i32>, flip_h: bool, flip_v: bool) -> BytesStart<'static> {
    let mut el = start("a:xfrm");
    if let Some(rotation) = rotation {
        el.push_attribute(("rot", rotation.to_string().as_str()));
    }
    if flip_h {
        el.push_attribute(("flipH", "1"));
    }
    if flip_v {
        el.push_attribute(("flipV", "1"));
    }
    el
}

fn write_shape_xfrm(
    w: &mut Writer<Cursor<Vec<u8>>>,
    offset: PointEmu,
    extent: Extent,
    rotation: Option<i32>,
    flip_h: bool,
    flip_v: bool,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(xfrm_start(rotation, flip_h, flip_v)))
        .map_err(pkg)?;
    write_point(w, "a:off", offset)?;
    write_ext(w, "a:ext", extent)?;
    w.write_event(Event::End(BytesEnd::new("a:xfrm")))
        .map_err(pkg)?;
    Ok(())
}

fn write_prst_geom(w: &mut Writer<Cursor<Vec<u8>>>, prst: &str) -> Result<(), ExportError> {
    write_prst_geom_with_adjustments(w, prst, &[])
}

fn write_prst_geom_with_adjustments(
    w: &mut Writer<Cursor<Vec<u8>>>,
    prst: &str,
    adjustments: &[ShapeAdjustment],
) -> Result<(), ExportError> {
    let mut geom = start("a:prstGeom");
    geom.push_attribute(("prst", prst));
    w.write_event(Event::Start(geom)).map_err(pkg)?;
    if adjustments.is_empty() {
        w.write_event(Event::Empty(start("a:avLst"))).map_err(pkg)?;
    } else {
        w.write_event(Event::Start(start("a:avLst"))).map_err(pkg)?;
        for adjustment in adjustments {
            let mut guide = start("a:gd");
            guide.push_attribute(("name", adjustment.name.as_str()));
            guide.push_attribute(("fmla", adjustment.formula.as_str()));
            w.write_event(Event::Empty(guide)).map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new("a:avLst")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("a:prstGeom")))
        .map_err(pkg)?;
    Ok(())
}

fn write_cust_geom(
    w: &mut Writer<Cursor<Vec<u8>>>,
    geometry: &crate::docs::model::v1::CustomGeometry,
    adjustments: &[ShapeAdjustment],
) -> Result<(), ExportError> {
    use crate::docs::model::v1::{AdjustHandle, GeometryValue, PathFill, ShapePathCommand};

    let guides = |w: &mut Writer<Cursor<Vec<u8>>>,
                  name: &str,
                  list: &[ShapeAdjustment]|
     -> Result<(), ExportError> {
        if list.is_empty() {
            return w.write_event(Event::Empty(start(name))).map_err(pkg);
        }
        w.write_event(Event::Start(start(name))).map_err(pkg)?;
        for guide in list {
            let mut element = start("a:gd");
            element.push_attribute(("name", guide.name.as_str()));
            element.push_attribute(("fmla", guide.formula.as_str()));
            w.write_event(Event::Empty(element)).map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new(name))).map_err(pkg)
    };
    let pos = |w: &mut Writer<Cursor<Vec<u8>>>,
               name: &str,
               point: &crate::docs::model::v1::GeometryPoint|
     -> Result<(), ExportError> {
        let mut element = start(name);
        element.push_attribute(("x", point.x.token().as_str()));
        element.push_attribute(("y", point.y.token().as_str()));
        w.write_event(Event::Empty(element)).map_err(pkg)
    };

    w.write_event(Event::Start(start("a:custGeom")))
        .map_err(pkg)?;
    guides(w, "a:avLst", adjustments)?;
    guides(w, "a:gdLst", &geometry.guides)?;

    if geometry.handles.is_empty() {
        w.write_event(Event::Empty(start("a:ahLst"))).map_err(pkg)?;
    } else {
        w.write_event(Event::Start(start("a:ahLst"))).map_err(pkg)?;
        for handle in &geometry.handles {
            let (name, attributes) = match handle {
                AdjustHandle::Xy {
                    guide_x,
                    min_x,
                    max_x,
                    guide_y,
                    min_y,
                    max_y,
                    ..
                } => (
                    "a:ahXY",
                    [
                        ("gdRefX", guide_x.clone()),
                        ("minX", min_x.as_ref().map(GeometryValue::token)),
                        ("maxX", max_x.as_ref().map(GeometryValue::token)),
                        ("gdRefY", guide_y.clone()),
                        ("minY", min_y.as_ref().map(GeometryValue::token)),
                        ("maxY", max_y.as_ref().map(GeometryValue::token)),
                    ],
                ),
                AdjustHandle::Polar {
                    guide_radius,
                    min_radius,
                    max_radius,
                    guide_angle,
                    min_angle,
                    max_angle,
                    ..
                } => (
                    "a:ahPolar",
                    [
                        ("gdRefR", guide_radius.clone()),
                        ("minR", min_radius.as_ref().map(GeometryValue::token)),
                        ("maxR", max_radius.as_ref().map(GeometryValue::token)),
                        ("gdRefAng", guide_angle.clone()),
                        ("minAng", min_angle.as_ref().map(GeometryValue::token)),
                        ("maxAng", max_angle.as_ref().map(GeometryValue::token)),
                    ],
                ),
            };
            let mut element = start(name);
            for (attribute, value) in &attributes {
                if let Some(value) = value {
                    element.push_attribute((*attribute, value.as_str()));
                }
            }
            w.write_event(Event::Start(element)).map_err(pkg)?;
            pos(w, "a:pos", handle.position())?;
            w.write_event(Event::End(BytesEnd::new(name)))
                .map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new("a:ahLst")))
            .map_err(pkg)?;
    }

    if geometry.connections.is_empty() {
        w.write_event(Event::Empty(start("a:cxnLst")))
            .map_err(pkg)?;
    } else {
        w.write_event(Event::Start(start("a:cxnLst")))
            .map_err(pkg)?;
        for site in &geometry.connections {
            let mut element = start("a:cxn");
            element.push_attribute(("ang", site.angle.token().as_str()));
            w.write_event(Event::Start(element)).map_err(pkg)?;
            pos(w, "a:pos", &site.position)?;
            w.write_event(Event::End(BytesEnd::new("a:cxn")))
                .map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new("a:cxnLst")))
            .map_err(pkg)?;
    }

    if let Some(rect) = &geometry.text_rect {
        let mut element = start("a:rect");
        element.push_attribute(("l", rect.left.token().as_str()));
        element.push_attribute(("t", rect.top.token().as_str()));
        element.push_attribute(("r", rect.right.token().as_str()));
        element.push_attribute(("b", rect.bottom.token().as_str()));
        w.write_event(Event::Empty(element)).map_err(pkg)?;
    }

    w.write_event(Event::Start(start("a:pathLst")))
        .map_err(pkg)?;
    for path in &geometry.paths {
        let mut element = start("a:path");
        if path.width_emu > 0 {
            element.push_attribute(("w", path.width_emu.to_string().as_str()));
        }
        if path.height_emu > 0 {
            element.push_attribute(("h", path.height_emu.to_string().as_str()));
        }
        if path.fill != PathFill::Norm {
            element.push_attribute(("fill", path.fill.token()));
        }
        if !path.stroke {
            element.push_attribute(("stroke", "0"));
        }
        if !path.extrusion_ok {
            element.push_attribute(("extrusionOk", "0"));
        }
        w.write_event(Event::Start(element)).map_err(pkg)?;
        for command in &path.commands {
            let name = match command {
                ShapePathCommand::MoveTo { .. } => "a:moveTo",
                ShapePathCommand::LineTo { .. } => "a:lnTo",
                ShapePathCommand::CubicBezTo { .. } => "a:cubicBezTo",
                ShapePathCommand::QuadBezTo { .. } => "a:quadBezTo",
                ShapePathCommand::Close => {
                    w.write_event(Event::Empty(start("a:close"))).map_err(pkg)?;
                    continue;
                }
                ShapePathCommand::ArcTo {
                    width_radius,
                    height_radius,
                    start_angle,
                    swing_angle,
                } => {
                    let mut arc = start("a:arcTo");
                    arc.push_attribute(("wR", width_radius.token().as_str()));
                    arc.push_attribute(("hR", height_radius.token().as_str()));
                    arc.push_attribute(("stAng", start_angle.token().as_str()));
                    arc.push_attribute(("swAng", swing_angle.token().as_str()));
                    w.write_event(Event::Empty(arc)).map_err(pkg)?;
                    continue;
                }
            };
            w.write_event(Event::Start(start(name))).map_err(pkg)?;
            for point in command.points() {
                pos(w, "a:pt", point)?;
            }
            w.write_event(Event::End(BytesEnd::new(name)))
                .map_err(pkg)?;
        }
        w.write_event(Event::End(BytesEnd::new("a:path")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("a:pathLst")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:custGeom")))
        .map_err(pkg)?;
    Ok(())
}

fn geometry_prst(geometry: ShapeGeometry) -> &'static str {
    geometry.preset_token().unwrap_or("rect")
}

fn write_srgb_color(w: &mut Writer<Cursor<Vec<u8>>>, color: Rgba) -> Result<(), ExportError> {
    let mut srgb = start("a:srgbClr");
    srgb.push_attribute(("val", hex_rgb(color).as_str()));
    if color.a == u8::MAX {
        w.write_event(Event::Empty(srgb)).map_err(pkg)?;
    } else {
        w.write_event(Event::Start(srgb)).map_err(pkg)?;
        let mut alpha = start("a:alpha");
        let alpha_value = (u32::from(color.a) * 100_000 + 127) / 255;
        alpha.push_attribute(("val", alpha_value.to_string().as_str()));
        w.write_event(Event::Empty(alpha)).map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("a:srgbClr")))
            .map_err(pkg)?;
    }
    Ok(())
}

fn write_solid_fill(w: &mut Writer<Cursor<Vec<u8>>>, color: Rgba) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("a:solidFill")))
        .map_err(pkg)?;
    write_srgb_color(w, color)?;
    w.write_event(Event::End(BytesEnd::new("a:solidFill")))
        .map_err(pkg)?;
    Ok(())
}

fn write_fill(w: &mut Writer<Cursor<Vec<u8>>>, fill: &Fill) -> Result<(), ExportError> {
    match fill {
        Fill::Solid(color) => write_solid_fill(w, *color),
        Fill::Gradient { stops, kind } => write_grad_fill(w, stops, *kind),
    }
}

fn write_grad_fill(
    w: &mut Writer<Cursor<Vec<u8>>>,
    stops: &[GradientStop],
    kind: GradientKind,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("a:gradFill")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("a:gsLst"))).map_err(pkg)?;
    for stop in stops {
        let mut gs = start("a:gs");
        gs.push_attribute(("pos", stop.position.to_string().as_str()));
        w.write_event(Event::Start(gs)).map_err(pkg)?;
        write_srgb_color(w, stop.color)?;
        w.write_event(Event::End(BytesEnd::new("a:gs")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("a:gsLst")))
        .map_err(pkg)?;
    match kind {
        GradientKind::Linear { angle } => {
            let mut lin = start("a:lin");
            lin.push_attribute(("ang", angle.to_string().as_str()));
            w.write_event(Event::Empty(lin)).map_err(pkg)?;
        }
        GradientKind::Radial => {
            let mut path = start("a:path");
            path.push_attribute(("path", "circle"));
            w.write_event(Event::Empty(path)).map_err(pkg)?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("a:gradFill")))
        .map_err(pkg)?;
    Ok(())
}

fn write_outline(
    w: &mut Writer<Cursor<Vec<u8>>>,
    stroke: Option<ShapeStroke>,
) -> Result<(), ExportError> {
    match stroke {
        Some(stroke) => {
            let mut ln = start("a:ln");
            ln.push_attribute(("w", stroke.width_emu.to_string().as_str()));
            w.write_event(Event::Start(ln)).map_err(pkg)?;
            write_solid_fill(w, stroke.color)?;
            if let Some(dash) = stroke.dash {
                let mut prst = start("a:prstDash");
                prst.push_attribute(("val", dash_style_token(dash)));
                w.write_event(Event::Empty(prst)).map_err(pkg)?;
            }
            write_line_end(w, "a:headEnd", stroke.head_end)?;
            write_line_end(w, "a:tailEnd", stroke.tail_end)?;
            w.write_event(Event::End(BytesEnd::new("a:ln")))
                .map_err(pkg)?;
        }
        None => {
            w.write_event(Event::Start(start("a:ln"))).map_err(pkg)?;
            w.write_event(Event::Empty(start("a:noFill")))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("a:ln")))
                .map_err(pkg)?;
        }
    }
    Ok(())
}

fn push_allow_overlap(el: &mut BytesStart<'_>, allow: bool) {
    el.push_attribute(("allowOverlap", if allow { "1" } else { "0" }));
}

fn write_effect_list(
    w: &mut Writer<Cursor<Vec<u8>>>,
    shadow: Option<&ShapeShadow>,
) -> Result<(), ExportError> {
    let Some(shadow) = shadow else {
        return Ok(());
    };
    w.write_event(Event::Start(start("a:effectLst")))
        .map_err(pkg)?;
    let mut el = start("a:outerShdw");
    el.push_attribute(("blurRad", shadow.blur_rad_emu.to_string().as_str()));
    el.push_attribute(("dist", shadow.dist_emu.to_string().as_str()));
    el.push_attribute(("dir", shadow.dir.to_string().as_str()));
    for (name, value) in [
        ("sx", shadow.sx),
        ("sy", shadow.sy),
        ("kx", shadow.kx),
        ("ky", shadow.ky),
    ] {
        if let Some(value) = value {
            el.push_attribute((name, value.to_string().as_str()));
        }
    }
    if let Some(alignment) = shadow.alignment {
        el.push_attribute(("algn", alignment.token()));
    }
    if let Some(rotate) = shadow.rot_with_shape {
        el.push_attribute(("rotWithShape", if rotate { "1" } else { "0" }));
    }
    w.write_event(Event::Start(el)).map_err(pkg)?;
    write_srgb_color(w, shadow.color)?;
    w.write_event(Event::End(BytesEnd::new("a:outerShdw")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:effectLst")))
        .map_err(pkg)?;
    Ok(())
}

fn write_line_end(
    w: &mut Writer<Cursor<Vec<u8>>>,
    tag: &str,
    line_end: Option<LineEnd>,
) -> Result<(), ExportError> {
    let Some(line_end) = line_end else {
        return Ok(());
    };
    let mut el = start(tag);
    el.push_attribute(("type", line_end_kind_token(line_end.kind)));
    if let Some(width) = line_end.width {
        el.push_attribute(("w", line_end_size_token(width)));
    }
    if let Some(length) = line_end.length {
        el.push_attribute(("len", line_end_size_token(length)));
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn dash_style_token(dash: DashStyle) -> &'static str {
    match dash {
        DashStyle::Solid => "solid",
        DashStyle::Dot => "dot",
        DashStyle::Dash => "dash",
        DashStyle::LargeDash => "lgDash",
        DashStyle::DashDot => "dashDot",
        DashStyle::LargeDashDot => "lgDashDot",
        DashStyle::LargeDashDotDot => "lgDashDotDot",
        DashStyle::SystemDash => "sysDash",
        DashStyle::SystemDot => "sysDot",
        DashStyle::SystemDashDot => "sysDashDot",
        DashStyle::SystemDashDotDot => "sysDashDotDot",
    }
}

fn line_end_kind_token(kind: LineEndKind) -> &'static str {
    match kind {
        LineEndKind::None => "none",
        LineEndKind::Triangle => "triangle",
        LineEndKind::Stealth => "stealth",
        LineEndKind::Diamond => "diamond",
        LineEndKind::Oval => "oval",
        LineEndKind::Arrow => "arrow",
    }
}

fn line_end_size_token(size: LineEndSize) -> &'static str {
    match size {
        LineEndSize::Small => "sm",
        LineEndSize::Medium => "med",
        LineEndSize::Large => "lg",
    }
}

fn hex_rgb(color: Rgba) -> String {
    format!("{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

fn close_group_drawing(w: &mut Writer<Cursor<Vec<u8>>>) -> Result<(), ExportError> {
    w.write_event(Event::End(BytesEnd::new("wp:anchor")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:drawing")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    Ok(())
}

fn write_position_h(
    w: &mut Writer<Cursor<Vec<u8>>>,
    horizontal: &AnchorHorizontal,
) -> Result<(), ExportError> {
    let mut el = start("wp:positionH");
    el.push_attribute((
        "relativeFrom",
        horizontal_anchor_str(horizontal.relative_from),
    ));
    w.write_event(Event::Start(el)).map_err(pkg)?;
    match horizontal.position {
        HorizontalPosition::Offset(emu) => write_text_child(w, "wp:posOffset", &emu.to_string())?,
        HorizontalPosition::Align(align) => {
            write_text_child(w, "wp:align", horizontal_align_str(align))?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("wp:positionH")))
        .map_err(pkg)?;
    Ok(())
}

fn write_position_v(
    w: &mut Writer<Cursor<Vec<u8>>>,
    vertical: &AnchorVertical,
) -> Result<(), ExportError> {
    let mut el = start("wp:positionV");
    el.push_attribute(("relativeFrom", vertical_anchor_str(vertical.relative_from)));
    w.write_event(Event::Start(el)).map_err(pkg)?;
    match vertical.position {
        VerticalPosition::Offset(emu) => write_text_child(w, "wp:posOffset", &emu.to_string())?,
        VerticalPosition::Align(align) => {
            write_text_child(w, "wp:align", vertical_align_str(align))?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("wp:positionV")))
        .map_err(pkg)?;
    Ok(())
}

fn write_text_child(
    w: &mut Writer<Cursor<Vec<u8>>>,
    tag: &str,
    text: &str,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start(tag))).map_err(pkg)?;
    w.write_event(Event::Text(BytesText::new(text)))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
    Ok(())
}

fn push_relative_height(el: &mut BytesStart<'_>, relative_height: Option<u32>) {
    el.push_attribute((
        "relativeHeight",
        relative_height.unwrap_or(0).to_string().as_str(),
    ));
}

const BOUNDS_WRAP_POLYGON: [PointEmu; 5] = [
    PointEmu { x_emu: 0, y_emu: 0 },
    PointEmu {
        x_emu: 0,
        y_emu: 21_600,
    },
    PointEmu {
        x_emu: 21_600,
        y_emu: 21_600,
    },
    PointEmu {
        x_emu: 21_600,
        y_emu: 0,
    },
    PointEmu { x_emu: 0, y_emu: 0 },
];

fn write_wrap(
    w: &mut Writer<Cursor<Vec<u8>>>,
    wrap: WrapMode,
    side: Option<WrapSide>,
    polygon: Option<&[PointEmu]>,
) -> Result<(), ExportError> {
    match wrap {
        WrapMode::None => {
            w.write_event(Event::Empty(start("wp:wrapNone")))
                .map_err(pkg)?;
        }
        WrapMode::Square | WrapMode::Tight | WrapMode::Through => {
            let tag = match wrap {
                WrapMode::Square => "wp:wrapSquare",
                WrapMode::Tight => "wp:wrapTight",
                _ => "wp:wrapThrough",
            };
            let mut el = start(tag);
            el.push_attribute((
                "wrapText",
                wrap_side_str(side.unwrap_or(WrapSide::BothSides)),
            ));
            if matches!(wrap, WrapMode::Tight | WrapMode::Through) {
                let points = polygon
                    .filter(|points| points.len() >= 3)
                    .unwrap_or(&BOUNDS_WRAP_POLYGON);
                w.write_event(Event::Start(el)).map_err(pkg)?;
                write_wrap_polygon(w, points)?;
                w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
            } else {
                w.write_event(Event::Empty(el)).map_err(pkg)?;
            }
        }
        WrapMode::TopAndBottom => {
            w.write_event(Event::Empty(start("wp:wrapTopAndBottom")))
                .map_err(pkg)?;
        }
    }
    Ok(())
}

fn write_wrap_polygon(
    w: &mut Writer<Cursor<Vec<u8>>>,
    points: &[PointEmu],
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("wp:wrapPolygon")))
        .map_err(pkg)?;
    for (index, point) in points.iter().enumerate() {
        let tag = if index == 0 { "wp:start" } else { "wp:lineTo" };
        let mut el = start(tag);
        el.push_attribute(("x", point.x_emu.to_string().as_str()));
        el.push_attribute(("y", point.y_emu.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("wp:wrapPolygon")))
        .map_err(pkg)?;
    Ok(())
}

fn horizontal_anchor_str(anchor: HorizontalAnchor) -> &'static str {
    match anchor {
        HorizontalAnchor::Page => "page",
        HorizontalAnchor::Margin => "margin",
        HorizontalAnchor::Column => "column",
        HorizontalAnchor::Character => "character",
        HorizontalAnchor::LeftMargin => "leftMargin",
        HorizontalAnchor::RightMargin => "rightMargin",
        HorizontalAnchor::InsideMargin => "insideMargin",
        HorizontalAnchor::OutsideMargin => "outsideMargin",
    }
}

fn vertical_anchor_str(anchor: VerticalAnchor) -> &'static str {
    match anchor {
        VerticalAnchor::Page => "page",
        VerticalAnchor::Margin => "margin",
        VerticalAnchor::Paragraph => "paragraph",
        VerticalAnchor::Line => "line",
        VerticalAnchor::TopMargin => "topMargin",
        VerticalAnchor::BottomMargin => "bottomMargin",
        VerticalAnchor::InsideMargin => "insideMargin",
        VerticalAnchor::OutsideMargin => "outsideMargin",
    }
}

fn horizontal_align_str(align: HorizontalAlign) -> &'static str {
    match align {
        HorizontalAlign::Left => "left",
        HorizontalAlign::Center => "center",
        HorizontalAlign::Right => "right",
        HorizontalAlign::Inside => "inside",
        HorizontalAlign::Outside => "outside",
    }
}

fn vertical_align_str(align: VerticalAlign) -> &'static str {
    match align {
        VerticalAlign::Top => "top",
        VerticalAlign::Center => "center",
        VerticalAlign::Bottom => "bottom",
        VerticalAlign::Inside => "inside",
        VerticalAlign::Outside => "outside",
    }
}

fn wrap_side_str(side: WrapSide) -> &'static str {
    match side {
        WrapSide::BothSides => "bothSides",
        WrapSide::Left => "left",
        WrapSide::Right => "right",
        WrapSide::Largest => "largest",
    }
}

fn write_embedded_object(
    w: &mut Writer<Cursor<Vec<u8>>>,
    object: &EmbeddedObject,
    ctx: &Ctx,
) -> Result<(), ExportError> {
    if let Some(available) = ctx.embedded_parts
        && !std::iter::once(&object.part)
            .chain(object.extra_parts.iter())
            .all(|part| available.contains(&part.part_name))
    {
        return Ok(());
    }
    let label = ObjectLabel::frame(
        ctx.defs,
        ctx.doc_pr_ids,
        object.id,
        ObjectName::GENERIC_OBJECT,
    );
    match &object.kind {
        EmbeddedKind::Chart => write_graphic_object(w, object, label, CHART_URI, |w| {
            let mut chart = start("c:chart");
            chart.push_attribute(("r:id", object.part.relationship_id.as_str()));
            w.write_event(Event::Empty(chart)).map_err(pkg)
        }),
        EmbeddedKind::Diagram => write_graphic_object(w, object, label, DIAGRAM_URI, |w| {
            let mut rel_ids = start("dgm:relIds");
            for part in std::iter::once(&object.part).chain(object.extra_parts.iter()) {
                if let Some(attr) = diagram_rel_attr(&part.relationship_type) {
                    rel_ids.push_attribute((attr, part.relationship_id.as_str()));
                }
            }
            w.write_event(Event::Empty(rel_ids)).map_err(pkg)
        }),
        EmbeddedKind::OleObject => write_ole_object(w, object, ctx),
        EmbeddedKind::Other(uri) => write_graphic_object(w, object, label, uri, |_| Ok(())),
    }
}

fn diagram_rel_attr(relationship_type: &str) -> Option<&'static str> {
    match relationship_type.rsplit('/').next() {
        Some("diagramData") => Some("r:dm"),
        Some("diagramLayout") => Some("r:lo"),
        Some("diagramQuickStyle") => Some("r:qs"),
        Some("diagramColors") => Some("r:cs"),
        _ => None,
    }
}

fn write_graphic_object(
    w: &mut Writer<Cursor<Vec<u8>>>,
    object: &EmbeddedObject,
    label: ObjectLabel<'_>,
    uri: &str,
    body: impl FnOnce(&mut Writer<Cursor<Vec<u8>>>) -> Result<(), ExportError>,
) -> Result<(), ExportError> {
    let extent = &object.extent;
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    w.write_event(Event::Start(start("w:drawing")))
        .map_err(pkg)?;
    let frame_tag = if let Some(anchor) = &object.anchor {
        let mut el = start("wp:anchor");
        let dist_t = anchor.wrap_distances.top_emu.to_string();
        let dist_b = anchor.wrap_distances.bottom_emu.to_string();
        let dist_l = anchor.wrap_distances.start_emu.to_string();
        let dist_r = anchor.wrap_distances.end_emu.to_string();
        el.push_attribute(("distT", dist_t.as_str()));
        el.push_attribute(("distB", dist_b.as_str()));
        el.push_attribute(("distL", dist_l.as_str()));
        el.push_attribute(("distR", dist_r.as_str()));
        el.push_attribute(("simplePos", "0"));
        push_relative_height(&mut el, object.relative_height);
        el.push_attribute(("behindDoc", if anchor.behind_doc { "1" } else { "0" }));
        el.push_attribute(("locked", "0"));
        el.push_attribute(("layoutInCell", "1"));
        push_allow_overlap(&mut el, anchor.allow_overlap);
        w.write_event(Event::Start(el)).map_err(pkg)?;
        let mut simple_pos = start("wp:simplePos");
        simple_pos.push_attribute(("x", "0"));
        simple_pos.push_attribute(("y", "0"));
        w.write_event(Event::Empty(simple_pos)).map_err(pkg)?;
        write_position_h(w, &anchor.horizontal)?;
        write_position_v(w, &anchor.vertical)?;
        let mut ext = start("wp:extent");
        ext.push_attribute(("cx", extent.width_emu.to_string().as_str()));
        ext.push_attribute(("cy", extent.height_emu.to_string().as_str()));
        w.write_event(Event::Empty(ext)).map_err(pkg)?;
        write_wrap(
            w,
            anchor.wrap,
            anchor.wrap_text,
            anchor.wrap_polygon.as_deref(),
        )?;
        "wp:anchor"
    } else {
        let mut inline = start("wp:inline");
        for name in ["distT", "distB", "distL", "distR"] {
            inline.push_attribute((name, "0"));
        }
        w.write_event(Event::Start(inline)).map_err(pkg)?;
        let mut ext = start("wp:extent");
        ext.push_attribute(("cx", extent.width_emu.to_string().as_str()));
        ext.push_attribute(("cy", extent.height_emu.to_string().as_str()));
        w.write_event(Event::Empty(ext)).map_err(pkg)?;
        "wp:inline"
    };
    let mut doc_pr = start("wp:docPr");
    label.push_doc_pr_id(&mut doc_pr);
    label.push_name(&mut doc_pr);
    label.push_title(&mut doc_pr);
    w.write_event(Event::Empty(doc_pr)).map_err(pkg)?;
    label.write_frame_locks(w)?;
    w.write_event(Event::Start(start("a:graphic")))
        .map_err(pkg)?;
    let mut graphic_data = start("a:graphicData");
    graphic_data.push_attribute(("uri", uri));
    w.write_event(Event::Start(graphic_data)).map_err(pkg)?;
    body(w)?;
    w.write_event(Event::End(BytesEnd::new("a:graphicData")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:graphic")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new(frame_tag)))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:drawing")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    Ok(())
}

fn write_ole_object(
    w: &mut Writer<Cursor<Vec<u8>>>,
    object: &EmbeddedObject,
    ctx: &Ctx,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    let mut el = start("w:object");
    let dxa = (object.extent.width_emu / 635).to_string();
    let dya = (object.extent.height_emu / 635).to_string();
    el.push_attribute(("w:dxaOrig", dxa.as_str()));
    el.push_attribute(("w:dyaOrig", dya.as_str()));
    w.write_event(Event::Start(el)).map_err(pkg)?;
    let preview_rel = object
        .preview
        .and_then(|id| ctx.media.get(&id))
        .map(|reference| reference.relationship_id.clone());
    if let Some(rel_id) = &preview_rel {
        let mut shape = start("v:shape");
        shape.push_attribute(("id", "_x0000_i1025"));
        shape.push_attribute(("type", "#_x0000_t75"));
        let style = format!(
            "width:{:.2}pt;height:{:.2}pt",
            object.extent.width_emu as f64 / 12_700.0,
            object.extent.height_emu as f64 / 12_700.0,
        );
        shape.push_attribute(("style", style.as_str()));
        w.write_event(Event::Start(shape)).map_err(pkg)?;
        let mut imagedata = start("v:imagedata");
        imagedata.push_attribute(("r:id", rel_id.as_str()));
        imagedata.push_attribute(("o:title", ""));
        w.write_event(Event::Empty(imagedata)).map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("v:shape")))
            .map_err(pkg)?;
    }
    let mut ole = start("o:OLEObject");
    ole.push_attribute(("Type", "Embed"));
    if let Some(prog_id) = &object.prog_id {
        ole.push_attribute(("ProgID", prog_id.as_str()));
    }
    ole.push_attribute(("ShapeID", "_x0000_i1025"));
    ole.push_attribute(("DrawAspect", "Content"));
    ole.push_attribute(("r:id", object.part.relationship_id.as_str()));
    w.write_event(Event::Empty(ole)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:object")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    Ok(())
}

fn write_text_box(
    w: &mut Writer<Cursor<Vec<u8>>>,
    text_box: &TextBox,
    ctx: &mut Ctx,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("w:r"))).map_err(pkg)?;
    w.write_event(Event::Start(start("w:drawing")))
        .map_err(pkg)?;

    let frame_tag = if let Some(anchor) = &text_box.anchor {
        let mut frame = start("wp:anchor");
        let dist_t = anchor.wrap_distances.top_emu.to_string();
        let dist_b = anchor.wrap_distances.bottom_emu.to_string();
        let dist_l = anchor.wrap_distances.start_emu.to_string();
        let dist_r = anchor.wrap_distances.end_emu.to_string();
        frame.push_attribute(("distT", dist_t.as_str()));
        frame.push_attribute(("distB", dist_b.as_str()));
        frame.push_attribute(("distL", dist_l.as_str()));
        frame.push_attribute(("distR", dist_r.as_str()));
        frame.push_attribute(("simplePos", "0"));
        push_relative_height(&mut frame, text_box.relative_height);
        frame.push_attribute(("behindDoc", if anchor.behind_doc { "1" } else { "0" }));
        frame.push_attribute(("locked", "0"));
        frame.push_attribute(("layoutInCell", "1"));
        push_allow_overlap(&mut frame, anchor.allow_overlap);
        w.write_event(Event::Start(frame)).map_err(pkg)?;

        let mut simple_pos = start("wp:simplePos");
        simple_pos.push_attribute(("x", "0"));
        simple_pos.push_attribute(("y", "0"));
        w.write_event(Event::Empty(simple_pos)).map_err(pkg)?;
        write_position_h(w, &anchor.horizontal)?;
        write_position_v(w, &anchor.vertical)?;
        write_text_box_extent(
            w,
            text_box.extent.unwrap_or(Extent {
                width_emu: 0,
                height_emu: 0,
            }),
        )?;
        write_wrap(
            w,
            anchor.wrap,
            anchor.wrap_text,
            anchor.wrap_polygon.as_deref(),
        )?;
        "wp:anchor"
    } else {
        let mut frame = start("wp:inline");
        for name in ["distT", "distB", "distL", "distR"] {
            frame.push_attribute((name, "0"));
        }
        w.write_event(Event::Start(frame)).map_err(pkg)?;
        write_text_box_extent(
            w,
            text_box.extent.unwrap_or(Extent {
                width_emu: 0,
                height_emu: 0,
            }),
        )?;
        "wp:inline"
    };

    let label = ObjectLabel::frame(
        ctx.defs,
        ctx.doc_pr_ids,
        text_box.id,
        ObjectName::GENERIC_TEXT_BOX,
    );
    let mut doc_pr = start("wp:docPr");
    label.push_doc_pr_id(&mut doc_pr);
    label.push_name(&mut doc_pr);
    label.push_title(&mut doc_pr);
    w.write_event(Event::Empty(doc_pr)).map_err(pkg)?;
    label.write_frame_locks(w)?;
    w.write_event(Event::Start(start("a:graphic")))
        .map_err(pkg)?;
    let mut graphic_data = start("a:graphicData");
    graphic_data.push_attribute(("uri", WPS_NS));
    w.write_event(Event::Start(graphic_data)).map_err(pkg)?;
    w.write_event(Event::Start(start("wps:wsp"))).map_err(pkg)?;
    let mut c_nv_pr = start("wps:cNvPr");
    c_nv_pr.push_attribute(("id", "0"));
    label.push_inner_name(&mut c_nv_pr);
    label.push_inner_title(&mut c_nv_pr);
    w.write_event(Event::Empty(c_nv_pr)).map_err(pkg)?;
    label.write_object_locks(w, "wps:cNvSpPr", LockElement::Shape)?;
    w.write_event(Event::Start(start("wps:spPr")))
        .map_err(pkg)?;
    write_shape_xfrm(
        w,
        PointEmu { x_emu: 0, y_emu: 0 },
        text_box.extent.unwrap_or(Extent {
            width_emu: 0,
            height_emu: 0,
        }),
        None,
        false,
        false,
    )?;
    write_prst_geom(w, "rect")?;
    if let Some(fill) = &text_box.fill {
        write_fill(w, fill)?;
    }
    write_outline(w, text_box.border)?;
    write_effect_list(w, text_box.shadow.as_ref())?;
    w.write_event(Event::End(BytesEnd::new("wps:spPr")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("wps:txbx")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("w:txbxContent")))
        .map_err(pkg)?;
    for block in &text_box.blocks {
        write_block(w, block, ctx)?;
    }
    for tag in ["w:txbxContent", "wps:txbx"] {
        w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
    }
    write_text_box_body_properties(w, &text_box.body_properties)?;
    for tag in ["wps:wsp", "a:graphicData", "a:graphic"] {
        w.write_event(Event::End(BytesEnd::new(tag))).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new(frame_tag)))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:drawing")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(pkg)?;
    Ok(())
}

fn write_text_box_extent(
    w: &mut Writer<Cursor<Vec<u8>>>,
    extent: Extent,
) -> Result<(), ExportError> {
    let mut el = start("wp:extent");
    el.push_attribute(("cx", extent.width_emu.to_string().as_str()));
    el.push_attribute(("cy", extent.height_emu.to_string().as_str()));
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn write_text_box_body_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    properties: &TextBoxBodyProperties,
) -> Result<(), ExportError> {
    let mut body = start("wps:bodyPr");
    let rotation = properties.text_rotation.to_string();
    if properties.text_rotation != 0 {
        body.push_attribute(("rot", rotation.as_str()));
    }
    if properties.vertical_text != crate::docs::model::v1::TextBoxVerticalText::Horizontal {
        body.push_attribute(("vert", properties.vertical_text.token()));
    }
    let insets = properties.insets;
    let left = insets.left_emu.to_string();
    let top = insets.top_emu.to_string();
    let right = insets.right_emu.to_string();
    let bottom = insets.bottom_emu.to_string();
    if insets.left_emu != crate::docs::model::v1::TextBoxInsets::DEFAULT_HORIZONTAL_EMU {
        body.push_attribute(("lIns", left.as_str()));
    }
    if insets.top_emu != crate::docs::model::v1::TextBoxInsets::DEFAULT_VERTICAL_EMU {
        body.push_attribute(("tIns", top.as_str()));
    }
    if insets.right_emu != crate::docs::model::v1::TextBoxInsets::DEFAULT_HORIZONTAL_EMU {
        body.push_attribute(("rIns", right.as_str()));
    }
    if insets.bottom_emu != crate::docs::model::v1::TextBoxInsets::DEFAULT_VERTICAL_EMU {
        body.push_attribute(("bIns", bottom.as_str()));
    }
    match properties.vertical_anchor {
        TextBoxVerticalAnchor::Top => {}
        TextBoxVerticalAnchor::Center => body.push_attribute(("anchor", "ctr")),
        TextBoxVerticalAnchor::Bottom => body.push_attribute(("anchor", "b")),
    }
    if properties.horizontal_overflow == TextBoxHorizontalOverflow::Clip {
        body.push_attribute(("horzOverflow", "clip"));
    }
    match properties.vertical_overflow {
        TextBoxVerticalOverflow::Overflow => {}
        TextBoxVerticalOverflow::Clip => body.push_attribute(("vertOverflow", "clip")),
        TextBoxVerticalOverflow::Ellipsis => body.push_attribute(("vertOverflow", "ellipsis")),
    }
    match properties.auto_fit {
        TextBoxAutoFit::None => {
            w.write_event(Event::Empty(body)).map_err(pkg)?;
        }
        TextBoxAutoFit::Shape => {
            w.write_event(Event::Start(body)).map_err(pkg)?;
            w.write_event(Event::Empty(start("a:spAutoFit")))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("wps:bodyPr")))
                .map_err(pkg)?;
        }
        TextBoxAutoFit::Normal {
            font_scale,
            line_spacing_reduction,
        } => {
            w.write_event(Event::Start(body)).map_err(pkg)?;
            let mut normal = start("a:normAutofit");
            let font_scale_text = font_scale.to_string();
            let line_reduction_text = line_spacing_reduction.to_string();
            if font_scale != 100_000 {
                normal.push_attribute(("fontScale", font_scale_text.as_str()));
            }
            if line_spacing_reduction != 0 {
                normal.push_attribute(("lnSpcReduction", line_reduction_text.as_str()));
            }
            w.write_event(Event::Empty(normal)).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("wps:bodyPr")))
                .map_err(pkg)?;
        }
    }
    Ok(())
}

fn write_sdt_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    properties: &SdtProperties,
) -> Result<(), ExportError> {
    if *properties == SdtProperties::default() {
        return Ok(());
    }
    w.write_event(Event::Start(start("w:sdtPr"))).map_err(pkg)?;
    if let Some(run) = &properties.run_properties {
        if *run == RunProperties::default() {
            w.write_event(Event::Empty(start("w:rPr"))).map_err(pkg)?;
        } else {
            write_run_properties(w, run)?;
        }
    }
    for (value, name) in [
        (&properties.alias, "w:alias"),
        (&properties.tag, "w:tag"),
        (&properties.control_id, "w:id"),
    ] {
        if let Some(value) = value {
            write_val_element(w, name, value)?;
        }
    }
    if let Some(color) = &properties.color {
        let mut el = start("w15:color");
        el.push_attribute(("w:val", color.as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(lock) = properties.lock {
        write_val_element(w, "w:lock", sdt_lock_token(lock))?;
    }
    if let Some(placeholder) = &properties.placeholder {
        w.write_event(Event::Start(start("w:placeholder")))
            .map_err(pkg)?;
        write_val_element(w, "w:docPart", placeholder)?;
        w.write_event(Event::End(BytesEnd::new("w:placeholder")))
            .map_err(pkg)?;
    }
    if properties.temporary {
        w.write_event(Event::Empty(start("w:temporary")))
            .map_err(pkg)?;
    }
    if properties.showing_placeholder {
        w.write_event(Event::Empty(start("w:showingPlcHdr")))
            .map_err(pkg)?;
    }
    if let Some(binding) = &properties.data_binding {
        let mut el = start("w:dataBinding");
        el.push_attribute(("w:xpath", binding.xpath.as_str()));
        if let Some(store_item_id) = &binding.store_item_id {
            el.push_attribute(("w:storeItemID", store_item_id.as_str()));
        }
        if let Some(prefix_mappings) = &binding.prefix_mappings {
            el.push_attribute(("w:prefixMappings", prefix_mappings.as_str()));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    write_sdt_control(w, properties)?;
    w.write_event(Event::End(BytesEnd::new("w:sdtPr")))
        .map_err(pkg)?;
    Ok(())
}

fn write_sdt_control(
    w: &mut Writer<Cursor<Vec<u8>>>,
    properties: &SdtProperties,
) -> Result<(), ExportError> {
    let Some(kind) = properties.control_kind else {
        return Ok(());
    };
    match kind {
        SdtControlKind::ComboBox | SdtControlKind::DropDownList => {
            let element = sdt_kind_element(kind);
            let items = match &properties.data {
                Some(SdtControlData::List(items)) => items.as_slice(),
                _ => &[][..],
            };
            write_sdt_list(w, element, items)?;
        }
        SdtControlKind::Date => {
            let date = match &properties.data {
                Some(SdtControlData::Date(date)) => Some(date),
                _ => None,
            };
            write_sdt_date(w, date)?;
        }
        SdtControlKind::Checkbox => {
            let checkbox = match &properties.data {
                Some(SdtControlData::Checkbox(checkbox)) => Some(checkbox),
                _ => None,
            };
            write_sdt_checkbox(w, checkbox)?;
        }
        SdtControlKind::BuildingBlockGallery => {
            let element = sdt_kind_element(kind);
            if properties.gallery.is_none()
                && properties.category.is_none()
                && !properties.doc_part_unique
            {
                w.write_event(Event::Empty(start(element))).map_err(pkg)?;
            } else {
                w.write_event(Event::Start(start(element))).map_err(pkg)?;
                if let Some(gallery) = &properties.gallery {
                    write_val_element(w, "w:docPartGallery", gallery)?;
                }
                if let Some(category) = &properties.category {
                    write_val_element(w, "w:docPartCategory", category)?;
                }
                if properties.doc_part_unique {
                    w.write_event(Event::Empty(start("w:docPartUnique")))
                        .map_err(pkg)?;
                }
                w.write_event(Event::End(BytesEnd::new(element)))
                    .map_err(pkg)?;
            }
        }
        _ => {
            w.write_event(Event::Empty(start(sdt_kind_element(kind))))
                .map_err(pkg)?;
        }
    }
    Ok(())
}

fn write_sdt_list(
    w: &mut Writer<Cursor<Vec<u8>>>,
    element: &str,
    items: &[SdtListItem],
) -> Result<(), ExportError> {
    if items.is_empty() {
        w.write_event(Event::Empty(start(element))).map_err(pkg)?;
        return Ok(());
    }
    w.write_event(Event::Start(start(element))).map_err(pkg)?;
    for item in items {
        let mut el = start("w:listItem");
        if let Some(display) = &item.display {
            el.push_attribute(("w:displayText", display.as_str()));
        }
        el.push_attribute(("w:value", item.value.as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new(element)))
        .map_err(pkg)?;
    Ok(())
}

fn write_sdt_date(
    w: &mut Writer<Cursor<Vec<u8>>>,
    date: Option<&SdtDate>,
) -> Result<(), ExportError> {
    let mut el = start("w:date");
    if let Some(full_date) = date.and_then(|date| date.full_date.as_deref()) {
        el.push_attribute(("w:fullDate", full_date));
    }
    let has_children = date.is_some_and(|date| {
        date.date_format.is_some()
            || date.lid.is_some()
            || date.store_mapped_as.is_some()
            || date.calendar.is_some()
    });
    if !has_children {
        w.write_event(Event::Empty(el)).map_err(pkg)?;
        return Ok(());
    }
    w.write_event(Event::Start(el)).map_err(pkg)?;
    let date = date.expect("has_children implies a date detail");
    if let Some(date_format) = &date.date_format {
        write_val_element(w, "w:dateFormat", date_format)?;
    }
    if let Some(lid) = &date.lid {
        write_val_element(w, "w:lid", lid)?;
    }
    if let Some(store_mapped_as) = &date.store_mapped_as {
        write_val_element(w, "w:storeMappedDataAs", store_mapped_as)?;
    }
    if let Some(calendar) = &date.calendar {
        write_val_element(w, "w:calendar", calendar)?;
    }
    w.write_event(Event::End(BytesEnd::new("w:date")))
        .map_err(pkg)?;
    Ok(())
}

fn write_sdt_checkbox(
    w: &mut Writer<Cursor<Vec<u8>>>,
    checkbox: Option<&SdtCheckbox>,
) -> Result<(), ExportError> {
    let Some(checkbox) = checkbox else {
        w.write_event(Event::Empty(start("w14:checkbox")))
            .map_err(pkg)?;
        return Ok(());
    };
    w.write_event(Event::Start(start("w14:checkbox")))
        .map_err(pkg)?;
    let mut checked = start("w14:checked");
    checked.push_attribute(("w14:val", if checkbox.checked { "1" } else { "0" }));
    w.write_event(Event::Empty(checked)).map_err(pkg)?;
    for (symbol, name) in [
        (&checkbox.checked_state, "w14:checkedState"),
        (&checkbox.unchecked_state, "w14:uncheckedState"),
    ] {
        if let Some(symbol) = symbol {
            write_sdt_checkbox_symbol(w, name, symbol)?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("w14:checkbox")))
        .map_err(pkg)?;
    Ok(())
}

fn write_sdt_checkbox_symbol(
    w: &mut Writer<Cursor<Vec<u8>>>,
    name: &str,
    symbol: &SdtCheckboxSymbol,
) -> Result<(), ExportError> {
    let mut el = start(name);
    el.push_attribute(("w14:val", symbol.val.as_str()));
    if let Some(font) = &symbol.font {
        el.push_attribute(("w14:font", font.as_str()));
    }
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn write_val_element(
    w: &mut Writer<Cursor<Vec<u8>>>,
    name: &str,
    value: &str,
) -> Result<(), ExportError> {
    let mut el = start(name);
    el.push_attribute(("w:val", value));
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn sdt_lock_token(lock: SdtLock) -> &'static str {
    match lock {
        SdtLock::Unlocked => "unlocked",
        SdtLock::SdtLocked => "sdtLocked",
        SdtLock::ContentLocked => "contentLocked",
        SdtLock::SdtContentLocked => "sdtContentLocked",
    }
}

fn sdt_kind_element(kind: SdtControlKind) -> &'static str {
    match kind {
        SdtControlKind::RichText => "w:richText",
        SdtControlKind::PlainText => "w:text",
        SdtControlKind::ComboBox => "w:comboBox",
        SdtControlKind::DropDownList => "w:dropDownList",
        SdtControlKind::Date => "w:date",
        SdtControlKind::Picture => "w:picture",
        SdtControlKind::Checkbox => "w14:checkbox",
        SdtControlKind::Group => "w:group",
        SdtControlKind::BuildingBlockGallery => "w:docPartObj",
        SdtControlKind::RepeatingSection => "w:repeatingSection",
        SdtControlKind::Citation => "w:citation",
        SdtControlKind::Bibliography => "w:bibliography",
    }
}

fn write_run_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    properties: &RunProperties,
) -> Result<(), ExportError> {
    if *properties == RunProperties::default() {
        return Ok(());
    }
    w.write_event(Event::Start(start("w:rPr"))).map_err(pkg)?;
    write_run_property_children(w, properties)?;
    w.write_event(Event::End(BytesEnd::new("w:rPr")))
        .map_err(pkg)?;
    Ok(())
}

fn write_run_property_children(
    w: &mut Writer<Cursor<Vec<u8>>>,
    properties: &RunProperties,
) -> Result<(), ExportError> {
    if let Some(mode) = properties.ligatures {
        let mut el = start("w14:ligatures");
        el.push_attribute((
            "xmlns:w14",
            "http://schemas.microsoft.com/office/word/2010/wordml",
        ));
        el.push_attribute((
            "xmlns:mc",
            "http://schemas.openxmlformats.org/markup-compatibility/2006",
        ));
        el.push_attribute(("mc:Ignorable", "w14"));
        el.push_attribute(("w14:val", mode.ooxml_token()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(style_ref) = properties.style_ref {
        let mut el = start("w:rStyle");
        el.push_attribute(("w:val", style_id_token(style_ref).as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if properties.font_ref.is_some()
        || properties.font_ref_h_ansi.is_some()
        || properties.font_ref_cs.is_some()
        || properties.font_ref_east_asia.is_some()
        || properties.font_hint.is_some()
    {
        let mut el = start("w:rFonts");
        push_font_slot(&mut el, "w:ascii", "w:asciiTheme", &properties.font_ref);
        push_font_slot(
            &mut el,
            "w:hAnsi",
            "w:hAnsiTheme",
            &properties.font_ref_h_ansi,
        );
        push_font_slot(
            &mut el,
            "w:eastAsia",
            "w:eastAsiaTheme",
            &properties.font_ref_east_asia,
        );
        push_font_slot(&mut el, "w:cs", "w:cstheme", &properties.font_ref_cs);
        if let Some(hint) = properties.font_hint {
            el.push_attribute(("w:hint", font_hint_token(hint)));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    for (value, name) in [
        (properties.bold, "w:b"),
        (properties.bold_complex, "w:bCs"),
        (properties.italic, "w:i"),
        (properties.italic_complex, "w:iCs"),
        (properties.strike, "w:strike"),
        (properties.double_strike, "w:dstrike"),
        (properties.all_caps, "w:caps"),
        (properties.small_caps, "w:smallCaps"),
        (properties.hidden, "w:vanish"),
        (properties.web_hidden, "w:webHidden"),
        (properties.no_proof, "w:noProof"),
        (properties.outline, "w:outline"),
        (properties.shadow, "w:shadow"),
        (properties.emboss, "w:emboss"),
        (properties.imprint, "w:imprint"),
        (properties.snap_to_grid, "w:snapToGrid"),
        (properties.rtl, "w:rtl"),
        (properties.spec_vanish, "w:specVanish"),
    ] {
        if let Some(on) = value {
            let mut el = start(name);
            if !on {
                el.push_attribute(("w:val", "0"));
            }
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
    }
    if let Some(on) = properties.underline {
        let mut el = start("w:u");
        if !on {
            el.push_attribute(("w:val", "none"));
        } else if let Some(style) = properties.underline_style {
            use crate::docs::model::v1::UnderlineStyle;
            let token = match style {
                UnderlineStyle::Single => "single",
                UnderlineStyle::Double => "double",
                UnderlineStyle::Thick => "thick",
                UnderlineStyle::Dotted => "dotted",
                UnderlineStyle::Dashed => "dash",
                UnderlineStyle::DotDash => "dotDash",
                UnderlineStyle::Wavy => "wave",
                UnderlineStyle::Words => "words",
            };
            if !matches!(style, UnderlineStyle::Single) {
                el.push_attribute(("w:val", token));
            }
        }
        let color;
        if let Some(rgb) = &properties.underline_color {
            color = format!("{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b);
            el.push_attribute(("w:color", color.as_str()));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    match &properties.color {
        Some(Color::Rgb(rgb)) => {
            let mut el = start("w:color");
            el.push_attribute((
                "w:val",
                format!("{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b).as_str(),
            ));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        Some(Color::Auto) => {
            let mut el = start("w:color");
            el.push_attribute(("w:val", "auto"));
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        Some(Color::Theme(theme)) => {
            let mut el = start("w:color");
            el.push_attribute(("w:val", "auto"));
            el.push_attribute(("w:themeColor", theme_color_token(theme.slot)));
            let tint_str;
            let shade_str;
            if let Some(tint) = theme.theme_tint {
                tint_str = format!("{tint:02X}");
                el.push_attribute(("w:themeTint", tint_str.as_str()));
            }
            if let Some(shade) = theme.theme_shade {
                shade_str = format!("{shade:02X}");
                el.push_attribute(("w:themeShade", shade_str.as_str()));
            }
            w.write_event(Event::Empty(el)).map_err(pkg)?;
        }
        None => {}
    }
    if let Some(size) = properties.size_half_points {
        let mut el = start("w:sz");
        el.push_attribute(("w:val", size.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(size) = properties.size_complex_half_points {
        let mut el = start("w:szCs");
        el.push_attribute(("w:val", size.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(edge) = &properties.border {
        write_border_edge(w, "w:bdr", edge)?;
    }
    write_shading(w, &properties.shading)?;
    if let Some(alignment) = properties.vertical_alignment {
        let mut el = start("w:vertAlign");
        el.push_attribute(("w:val", vertical_alignment_token(alignment)));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(highlight) = properties.highlight {
        let mut el = start("w:highlight");
        el.push_attribute(("w:val", highlight_token(highlight)));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(emphasis) = properties.emphasis {
        let mut el = start("w:em");
        el.push_attribute(("w:val", emphasis_token(emphasis)));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(spacing) = properties.character_spacing_twips {
        let mut el = start("w:spacing");
        el.push_attribute(("w:val", spacing.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(scale) = properties.character_scale_percent {
        let mut el = start("w:w");
        el.push_attribute(("w:val", scale.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(kern) = properties.kerning_half_points {
        let mut el = start("w:kern");
        el.push_attribute(("w:val", kern.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(position) = properties.position_half_points {
        let mut el = start("w:position");
        el.push_attribute(("w:val", position.to_string().as_str()));
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if let Some(language) = &properties.language {
        let mut el = start("w:lang");
        if let Some(v) = &language.value {
            el.push_attribute(("w:val", v.as_str()));
        }
        if let Some(v) = &language.east_asia {
            el.push_attribute(("w:eastAsia", v.as_str()));
        }
        if let Some(v) = &language.bidi {
            el.push_attribute(("w:bidi", v.as_str()));
        }
        w.write_event(Event::Empty(el)).map_err(pkg)?;
    }
    if properties.no_text_fill == Some(true) {
        let mut el = start("w14:textFill");
        el.push_attribute((
            "xmlns:w14",
            "http://schemas.microsoft.com/office/word/2010/wordml",
        ));
        el.push_attribute((
            "xmlns:mc",
            "http://schemas.openxmlformats.org/markup-compatibility/2006",
        ));
        el.push_attribute(("mc:Ignorable", "w14"));
        w.write_event(Event::Start(el)).map_err(pkg)?;
        w.write_event(Event::Empty(start("w14:noFill")))
            .map_err(pkg)?;
        w.write_event(Event::End(BytesEnd::new("w14:textFill")))
            .map_err(pkg)?;
    }
    if let Some(change) = &properties.prop_change {
        let mut el = start("w:rPrChange");
        push_prop_change_attrs(&mut el, change);
        w.write_event(Event::Start(el)).map_err(pkg)?;
        if change.prior.as_ref() == &RunProperties::default() {
            w.write_event(Event::Empty(start("w:rPr"))).map_err(pkg)?;
        } else {
            write_run_properties(w, change.prior.as_ref())?;
        }
        w.write_event(Event::End(BytesEnd::new("w:rPrChange")))
            .map_err(pkg)?;
    }
    Ok(())
}

fn push_font_slot(el: &mut BytesStart<'_>, named: &str, theme: &str, slot: &Option<FontRef>) {
    match slot {
        Some(FontRef::Named(font)) => el.push_attribute((named, font.name.as_str())),
        Some(FontRef::Theme(reference)) => {
            el.push_attribute((theme, theme_font_token(reference.slot)))
        }
        None => {}
    }
}

fn theme_font_token(slot: ThemeFontRef) -> &'static str {
    match slot {
        ThemeFontRef::MajorAscii => "majorAscii",
        ThemeFontRef::MajorHAnsi => "majorHAnsi",
        ThemeFontRef::MajorEastAsia => "majorEastAsia",
        ThemeFontRef::MajorBidi => "majorBidi",
        ThemeFontRef::MinorAscii => "minorAscii",
        ThemeFontRef::MinorHAnsi => "minorHAnsi",
        ThemeFontRef::MinorEastAsia => "minorEastAsia",
        ThemeFontRef::MinorBidi => "minorBidi",
    }
}

fn font_hint_token(hint: RunFontHint) -> &'static str {
    match hint {
        RunFontHint::Default => "default",
        RunFontHint::EastAsia => "eastAsia",
        RunFontHint::Cs => "cs",
    }
}

fn vertical_alignment_token(alignment: VerticalAlignment) -> &'static str {
    match alignment {
        VerticalAlignment::Baseline => "baseline",
        VerticalAlignment::Superscript => "superscript",
        VerticalAlignment::Subscript => "subscript",
    }
}

fn highlight_token(highlight: HighlightColor) -> &'static str {
    match highlight {
        HighlightColor::None => "none",
        HighlightColor::Black => "black",
        HighlightColor::Blue => "blue",
        HighlightColor::Cyan => "cyan",
        HighlightColor::DarkBlue => "darkBlue",
        HighlightColor::DarkCyan => "darkCyan",
        HighlightColor::DarkGray => "darkGray",
        HighlightColor::DarkGreen => "darkGreen",
        HighlightColor::DarkMagenta => "darkMagenta",
        HighlightColor::DarkRed => "darkRed",
        HighlightColor::DarkYellow => "darkYellow",
        HighlightColor::Green => "green",
        HighlightColor::LightGray => "lightGray",
        HighlightColor::Magenta => "magenta",
        HighlightColor::Red => "red",
        HighlightColor::White => "white",
        HighlightColor::Yellow => "yellow",
    }
}

fn tab_alignment_token(alignment: TabAlignment) -> &'static str {
    match alignment {
        TabAlignment::Start => "start",
        TabAlignment::Center => "center",
        TabAlignment::End => "end",
        TabAlignment::Decimal => "decimal",
        TabAlignment::Bar => "bar",
        TabAlignment::Clear => "clear",
    }
}

fn tab_leader_token(leader: TabLeader) -> &'static str {
    match leader {
        TabLeader::Dot => "dot",
        TabLeader::Hyphen => "hyphen",
        TabLeader::Underscore => "underscore",
        TabLeader::MiddleDot => "middleDot",
        TabLeader::Heavy => "heavy",
    }
}

fn emphasis_token(emphasis: EmphasisMark) -> &'static str {
    match emphasis {
        EmphasisMark::None => "none",
        EmphasisMark::Dot => "dot",
        EmphasisMark::Comma => "comma",
        EmphasisMark::Circle => "circle",
        EmphasisMark::UnderDot => "underDot",
    }
}

fn width_type_token(width_type: WidthType) -> &'static str {
    match width_type {
        WidthType::Dxa => "dxa",
        WidthType::Pct => "pct",
        WidthType::Auto => "auto",
        WidthType::Nil => "nil",
    }
}

fn write_table_width<W: std::io::Write>(
    w: &mut Writer<W>,
    name: &str,
    width: TableWidth,
) -> Result<(), ExportError> {
    let mut el = start(name);
    el.push_attribute(("w:type", width_type_token(width.width_type)));
    el.push_attribute(("w:w", width.value.to_string().as_str()));
    w.write_event(Event::Empty(el)).map_err(pkg)?;
    Ok(())
}

fn alignment_token(alignment: Alignment) -> &'static str {
    match alignment {
        Alignment::Start => "start",
        Alignment::Center => "center",
        Alignment::End => "end",
        Alignment::Justify => "both",
    }
}

fn break_token(kind: BreakKind) -> &'static str {
    match kind {
        BreakKind::Line => "textWrapping",
        BreakKind::Page => "page",
        BreakKind::Column => "column",
    }
}

pub(crate) fn pkg<E>(_: E) -> ExportError {
    ExportError::Package
}
