use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Write};

use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    Alignment, AnchoredDrawing, BlockNode, BlockSdt, BookmarkId, BreakKind, CellMargins,
    CellVerticalAlignment, Color, Comment, CommentId, CommentReference, DashStyle, DefinitionMap,
    Definitions, Document, DocumentDefaults, DrawingAnchor, Extent, Field, FieldKind, Fill,
    FontRef, FormFieldKind, GradientKind, GroupChild, GroupPicture, GroupShape, HeaderFooterKind,
    HeightRule, HorizontalAlign, HorizontalAnchor, HorizontalPosition, HyperlinkTarget,
    Indentation, InlineNode, LevelJustification, LevelSuffix, MediaId, Note, NoteId, NoteKind,
    NoteReference, NumberFormat, NumberingInstanceId, Paragraph, ParagraphProperties, PointEmu,
    Revision, RevisionKind, RowHeight, RunProperties, SdtControlKind, ShapeGeometry, Spacing,
    Style, StyleId, StyleKind, Table, TableCell, TableCellProperties, TableRow, TableRowProperties,
    TableWidth, TextBox, VerticalAlign, VerticalAlignment, VerticalAnchor, VerticalMerge,
    VerticalPosition, WidthType, WordprocessingGroup, WrapMode,
};
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

use crate::docs::odf::{
    CompatibilityEntry, CompatibilityReport, MANIFEST_PART, META_PART, MIMETYPE_PART, ModelOutcome,
    ODT_MIME, OdfError, RetentionOutcome,
};

const CONTENT_HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.4">"#;
const CONTENT_HEADER_PRESERVING: &str = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.4">"#;
const BODY_PREFIX: &str = "<office:body><office:text>";
const CONTENT_SUFFIX: &str = "</office:text></office:body></office:document-content>";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OdfExportLimits {
    pub max_content_bytes: usize,
    pub max_package_bytes: usize,
    pub max_blocks: usize,
    pub max_inline_nodes: usize,
    pub max_table_rows: usize,
    pub max_table_cells: usize,
    pub max_table_columns: usize,
    pub max_notes: usize,
    pub max_recursion_depth: usize,
    pub max_text_bytes: usize,
    pub max_report_features: usize,
}

impl OdfExportLimits {
    pub const HARD_MAX_CONTENT_BYTES: usize = 512 * 1024 * 1024;
    pub const HARD_MAX_PACKAGE_BYTES: usize = 1024 * 1024 * 1024;
    pub const HARD_MAX_BLOCKS: usize = 4_000_000;
    pub const HARD_MAX_INLINE_NODES: usize = 16_000_000;
    pub const HARD_MAX_TABLE_ROWS: usize = 2_000_000;
    pub const HARD_MAX_TABLE_CELLS: usize = 16_000_000;
    pub const HARD_MAX_TABLE_COLUMNS: usize = 16_384;
    pub const HARD_MAX_NOTES: usize = 2_000_000;
    pub const HARD_MAX_RECURSION_DEPTH: usize = 256;
    pub const HARD_MAX_TEXT_BYTES: usize = 512 * 1024 * 1024;
    pub const HARD_MAX_REPORT_FEATURES: usize = 16_384;

    pub fn validate(self) -> Result<(), OdfError> {
        for (limit, value, hard_ceiling) in [
            (
                "odt_export_content_bytes",
                self.max_content_bytes,
                Self::HARD_MAX_CONTENT_BYTES,
            ),
            (
                "odt_export_package_bytes",
                self.max_package_bytes,
                Self::HARD_MAX_PACKAGE_BYTES,
            ),
            ("odt_export_blocks", self.max_blocks, Self::HARD_MAX_BLOCKS),
            (
                "odt_export_inline_nodes",
                self.max_inline_nodes,
                Self::HARD_MAX_INLINE_NODES,
            ),
            (
                "odt_export_table_rows",
                self.max_table_rows,
                Self::HARD_MAX_TABLE_ROWS,
            ),
            (
                "odt_export_table_cells",
                self.max_table_cells,
                Self::HARD_MAX_TABLE_CELLS,
            ),
            (
                "odt_export_table_columns",
                self.max_table_columns,
                Self::HARD_MAX_TABLE_COLUMNS,
            ),
            ("odt_export_notes", self.max_notes, Self::HARD_MAX_NOTES),
            (
                "odt_export_recursion_depth",
                self.max_recursion_depth,
                Self::HARD_MAX_RECURSION_DEPTH,
            ),
            (
                "odt_export_text_bytes",
                self.max_text_bytes,
                Self::HARD_MAX_TEXT_BYTES,
            ),
            (
                "odt_export_report_features",
                self.max_report_features,
                Self::HARD_MAX_REPORT_FEATURES,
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

impl Default for OdfExportLimits {
    fn default() -> Self {
        Self {
            max_content_bytes: 128 * 1024 * 1024,
            max_package_bytes: 256 * 1024 * 1024,
            max_blocks: 500_000,
            max_inline_nodes: 4_000_000,
            max_table_rows: 1_000_000,
            max_table_cells: 4_000_000,
            max_table_columns: Self::HARD_MAX_TABLE_COLUMNS,
            max_notes: 250_000,
            max_recursion_depth: 64,
            max_text_bytes: 128 * 1024 * 1024,
            max_report_features: 4_096,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OdtExport {
    pub bytes: Vec<u8>,
    pub report: CompatibilityReport,
}

#[derive(Debug)]
struct Reporter {
    counts: BTreeMap<(String, ModelOutcome), u32>,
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

    fn record(&mut self, feature: &'static str, outcome: ModelOutcome) {
        let key = (feature.to_owned(), outcome);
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
                |((feature, model_outcome), occurrences)| CompatibilityEntry {
                    feature,
                    occurrences,
                    model_outcome,
                    retention_outcome: RetentionOutcome::NotRetained,
                },
            )
            .collect::<Vec<_>>();
        if self.overflow != 0 {
            entries.push(CompatibilityEntry {
                feature: "odt.export.report.overflow".to_owned(),
                occurrences: self.overflow,
                model_outcome: ModelOutcome::Omitted,
                retention_outcome: RetentionOutcome::NotRetained,
            });
        }
        entries.sort_by(|left, right| {
            left.feature
                .cmp(&right.feature)
                .then_with(|| left.model_outcome.cmp(&right.model_outcome))
        });
        CompatibilityReport { entries }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum OdtParagraphAlignment {
    Start,
    End,
    Center,
    Justify,
}

impl OdtParagraphAlignment {
    const fn name(self) -> &'static str {
        match self {
            Self::Start => "P_start",
            Self::End => "P_end",
            Self::Center => "P_center",
            Self::Justify => "P_justify",
        }
    }

    const fn value(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
            Self::Center => "center",
            Self::Justify => "justify",
        }
    }
}

impl From<Alignment> for OdtParagraphAlignment {
    fn from(value: Alignment) -> Self {
        match value {
            Alignment::Start => Self::Start,
            Alignment::End => Self::End,
            Alignment::Center => Self::Center,
            Alignment::Justify => Self::Justify,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct OdtParagraphStyle {
    alignment: Option<OdtParagraphAlignment>,
    margin_left_twips: Option<i32>,
    margin_right_twips: Option<i32>,
    text_indent_twips: Option<i32>,
    margin_top_twips: Option<i32>,
    margin_bottom_twips: Option<i32>,
    line_percent: Option<u16>,
    keep_next: Option<bool>,
    keep_together: Option<bool>,
    break_before: Option<bool>,
}

impl OdtParagraphStyle {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    fn name(&self) -> String {
        let base = match self.alignment {
            Some(alignment) => alignment.name().to_owned(),
            None => "P".to_owned(),
        };
        let mut non_alignment = self.clone();
        non_alignment.alignment = None;
        if non_alignment.is_empty() {
            return base;
        }
        format!("{base}_{:016x}", font_family_hash(&format!("{self:?}")))
    }
}

const AUTOMATIC_PARAGRAPH_STYLE_BASES: [&str; 5] =
    ["P", "P_start", "P_end", "P_center", "P_justify"];

fn is_automatic_paragraph_style_name(name: &str) -> bool {
    AUTOMATIC_PARAGRAPH_STYLE_BASES.iter().any(|base| {
        name == *base
            || name
                .strip_prefix(base)
                .and_then(|rest| rest.strip_prefix('_'))
                .is_some_and(|hex| {
                    hex.len() == 16
                        && hex
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                })
    })
}

fn assign_named_style_names(
    definitions: &Definitions,
    kind: StyleKind,
    is_reserved: impl Fn(&str) -> bool,
    mint_prefix: &str,
) -> BTreeMap<StyleId, String> {
    let mut used = BTreeSet::new();
    let mut minted = 0usize;
    let mut assigned = BTreeMap::new();
    for (id, style) in definitions.styles.iter() {
        if style.kind != kind {
            continue;
        }
        let candidate = style
            .name
            .as_deref()
            .filter(|name| is_ncname(name) && !is_reserved(name) && !used.contains(*name));
        let name = match candidate {
            Some(name) => name.to_owned(),
            None => loop {
                minted += 1;
                let name = format!("{mint_prefix}{minted}");
                if !used.contains(&name) {
                    break name;
                }
            },
        };
        used.insert(name.clone());
        assigned.insert(*id, name);
    }
    assigned
}

fn push_paragraph_properties(
    xml: &mut String,
    style: &OdtParagraphStyle,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    if let Some(alignment) = style.alignment {
        push_bounded(xml, " fo:text-align=\"", max_content_bytes)?;
        push_bounded(xml, alignment.value(), max_content_bytes)?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    for (attr, twips) in [
        ("fo:margin-left", style.margin_left_twips),
        ("fo:margin-right", style.margin_right_twips),
        ("fo:text-indent", style.text_indent_twips),
        ("fo:margin-top", style.margin_top_twips),
        ("fo:margin-bottom", style.margin_bottom_twips),
    ] {
        if let Some(twips) = twips {
            push_bounded(xml, " ", max_content_bytes)?;
            push_bounded(xml, attr, max_content_bytes)?;
            push_bounded(xml, "=\"", max_content_bytes)?;
            push_bounded(xml, &twips_to_pt(twips), max_content_bytes)?;
            push_bounded(xml, "\"", max_content_bytes)?;
        }
    }
    if let Some(percent) = style.line_percent {
        push_bounded(xml, " fo:line-height=\"", max_content_bytes)?;
        push_bounded(xml, &percent.to_string(), max_content_bytes)?;
        push_bounded(xml, "%\"", max_content_bytes)?;
    }
    if let Some(on) = style.keep_next {
        let value = if on {
            " fo:keep-with-next=\"always\""
        } else {
            " fo:keep-with-next=\"auto\""
        };
        push_bounded(xml, value, max_content_bytes)?;
    }
    if let Some(on) = style.keep_together {
        let value = if on {
            " fo:keep-together=\"always\""
        } else {
            " fo:keep-together=\"auto\""
        };
        push_bounded(xml, value, max_content_bytes)?;
    }
    if let Some(on) = style.break_before {
        let value = if on {
            " fo:break-before=\"page\""
        } else {
            " fo:break-before=\"auto\""
        };
        push_bounded(xml, value, max_content_bytes)?;
    }
    Ok(())
}

#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct OdtCellStyle {
    fill: Option<(u8, u8, u8)>,
    vertical_align: Option<OdtCellVAlign>,
    borders: OdtCellBorders,
    margins: OdtCellMargins,
}

#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct OdtCellBorders {
    top: Option<OdtBorderEdge>,
    left: Option<OdtBorderEdge>,
    bottom: Option<OdtBorderEdge>,
    right: Option<OdtBorderEdge>,
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct OdtCellMargins {
    top: Option<i32>,
    left: Option<i32>,
    bottom: Option<i32>,
    right: Option<i32>,
}

impl OdtCellMargins {
    fn from_model(margins: &CellMargins) -> Self {
        Self {
            top: margins.top_twips,
            left: margins.start_twips,
            bottom: margins.bottom_twips,
            right: margins.end_twips,
        }
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct OdtBorderEdge {
    size_eighth_points: Option<u32>,
    style: String,
    color: Option<(u8, u8, u8)>,
}

impl OdtBorderEdge {
    fn value(&self) -> String {
        let mut parts = Vec::new();
        if let Some(size) = self.size_eighth_points {
            parts.push(eighth_points_to_pt(size));
        }
        parts.push(self.style.clone());
        if let Some((red, green, blue)) = self.color {
            parts.push(format!("#{red:02x}{green:02x}{blue:02x}"));
        }
        parts.join(" ")
    }
}

impl From<&crate::docs::model::v1::BorderEdge> for OdtBorderEdge {
    fn from(edge: &crate::docs::model::v1::BorderEdge) -> Self {
        Self {
            size_eighth_points: edge.size_eighth_points,
            style: edge.style.clone(),
            color: edge.color.map(|color| (color.r, color.g, color.b)),
        }
    }
}

fn take_representable_border(
    edge: &mut Option<crate::docs::model::v1::BorderEdge>,
) -> Option<OdtBorderEdge> {
    if edge
        .as_ref()
        .is_some_and(|edge| edge.space_points.unwrap_or(0) == 0)
    {
        edge.take().as_ref().map(OdtBorderEdge::from)
    } else {
        None
    }
}

fn eighth_points_to_pt(eighths: u32) -> String {
    let thousandths = eighths * 125;
    let whole = thousandths / 1000;
    let frac = thousandths % 1000;
    if frac == 0 {
        format!("{whole}pt")
    } else {
        let mut digits = format!("{frac:03}");
        while digits.ends_with('0') {
            digits.pop();
        }
        format!("{whole}.{digits}pt")
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum OdtCellVAlign {
    Top,
    Middle,
    Bottom,
}

impl OdtCellVAlign {
    const fn value(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Middle => "middle",
            Self::Bottom => "bottom",
        }
    }
}

impl From<CellVerticalAlignment> for OdtCellVAlign {
    fn from(value: CellVerticalAlignment) -> Self {
        match value {
            CellVerticalAlignment::Top => Self::Top,
            CellVerticalAlignment::Center => Self::Middle,
            CellVerticalAlignment::Bottom => Self::Bottom,
        }
    }
}

impl OdtCellStyle {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    fn name(&self) -> String {
        let mut name = String::from("ce");
        if let Some((red, green, blue)) = self.fill {
            name.push_str(&format!("_c{red:02x}{green:02x}{blue:02x}"));
        }
        if let Some(valign) = self.vertical_align {
            name.push_str(match valign {
                OdtCellVAlign::Top => "_vt",
                OdtCellVAlign::Middle => "_vm",
                OdtCellVAlign::Bottom => "_vb",
            });
        }
        if self.borders != OdtCellBorders::default() {
            name.push_str(&format!(
                "_b{:016x}",
                font_family_hash(&format!("{:?}", self.borders))
            ));
        }
        if self.margins != OdtCellMargins::default() {
            name.push_str(&format!(
                "_p{:016x}",
                font_family_hash(&format!("{:?}", self.margins))
            ));
        }
        name
    }
}

fn push_cell_properties(
    xml: &mut String,
    style: &OdtCellStyle,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    if let Some((red, green, blue)) = style.fill {
        push_bounded(xml, " fo:background-color=\"#", max_content_bytes)?;
        push_bounded(
            xml,
            &format!("{red:02x}{green:02x}{blue:02x}"),
            max_content_bytes,
        )?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    if let Some(valign) = style.vertical_align {
        push_bounded(xml, " style:vertical-align=\"", max_content_bytes)?;
        push_bounded(xml, valign.value(), max_content_bytes)?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    let borders = &style.borders;
    if let (Some(top), Some(left), Some(bottom), Some(right)) =
        (&borders.top, &borders.left, &borders.bottom, &borders.right)
        && top == left
        && left == bottom
        && bottom == right
    {
        push_border_attribute(xml, "fo:border", top, max_content_bytes)?;
    } else {
        for (attr, edge) in [
            ("fo:border-top", &borders.top),
            ("fo:border-left", &borders.left),
            ("fo:border-bottom", &borders.bottom),
            ("fo:border-right", &borders.right),
        ] {
            if let Some(edge) = edge {
                push_border_attribute(xml, attr, edge, max_content_bytes)?;
            }
        }
    }
    let margins = &style.margins;
    if let (Some(top), Some(left), Some(bottom), Some(right)) =
        (margins.top, margins.left, margins.bottom, margins.right)
        && top == left
        && left == bottom
        && bottom == right
    {
        push_padding_attribute(xml, "fo:padding", top, max_content_bytes)?;
    } else {
        for (attr, edge) in [
            ("fo:padding-top", margins.top),
            ("fo:padding-left", margins.left),
            ("fo:padding-bottom", margins.bottom),
            ("fo:padding-right", margins.right),
        ] {
            if let Some(twips) = edge {
                push_padding_attribute(xml, attr, twips, max_content_bytes)?;
            }
        }
    }
    Ok(())
}

fn push_padding_attribute(
    xml: &mut String,
    attr: &str,
    twips: i32,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    push_bounded(xml, " ", max_content_bytes)?;
    push_bounded(xml, attr, max_content_bytes)?;
    push_bounded(xml, "=\"", max_content_bytes)?;
    push_bounded(xml, &twips_to_pt(twips), max_content_bytes)?;
    push_bounded(xml, "\"", max_content_bytes)?;
    Ok(())
}

fn push_border_attribute(
    xml: &mut String,
    attr: &str,
    edge: &OdtBorderEdge,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    push_bounded(xml, " ", max_content_bytes)?;
    push_bounded(xml, attr, max_content_bytes)?;
    push_bounded(xml, "=\"", max_content_bytes)?;
    push_escaped_attribute(xml, &edge.value(), max_content_bytes)?;
    push_bounded(xml, "\"", max_content_bytes)?;
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct OdtGradientDef {
    style: &'static str,
    start: (u8, u8, u8),
    end: (u8, u8, u8),
    angle_tenths: i32,
}

impl OdtGradientDef {
    fn name(&self) -> String {
        format!("grad{:016x}", font_family_hash(&format!("{self:?}")))
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct OdtDashDef {
    round: bool,
    dots1: u32,
    dots1_len_emu: i64,
    dots2: u32,
    dots2_len_emu: i64,
    distance_emu: i64,
}

impl OdtDashDef {
    fn from_style(style: DashStyle) -> Option<Self> {
        crate::docs::odf::content::dash_canonical(style).map(|canonical| Self {
            round: canonical.round,
            dots1: canonical.dots1,
            dots1_len_emu: canonical.dots1_len_emu,
            dots2: canonical.dots2,
            dots2_len_emu: canonical.dots2_len_emu,
            distance_emu: canonical.distance_emu,
        })
    }

    fn name(&self) -> String {
        format!("dash{:016x}", font_family_hash(&format!("{self:?}")))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct OdtGraphicStyle {
    wrap: Option<&'static str>,
    run_through: Option<&'static str>,
    margin_top: Option<i64>,
    margin_bottom: Option<i64>,
    margin_left: Option<i64>,
    margin_right: Option<i64>,
    fill: Option<(u8, u8, u8)>,
    fill_gradient: Option<OdtGradientDef>,
    fill_none: bool,
    stroke: Option<((u8, u8, u8), i64)>,
    stroke_dash: Option<OdtDashDef>,
    stroke_none: bool,
    horizontal_pos: Option<&'static str>,
    vertical_pos: Option<&'static str>,
    horizontal_rel: Option<&'static str>,
    vertical_rel: Option<&'static str>,
    mirror_h: bool,
    mirror_v: bool,
    border: Option<((u8, u8, u8), i64)>,
}

impl OdtGraphicStyle {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    fn name(&self) -> String {
        use std::fmt::Write as _;
        let mut key = String::new();
        if let Some(v) = self.wrap {
            let _ = write!(key, "wrap={v};");
        }
        if let Some(v) = self.run_through {
            let _ = write!(key, "rt={v};");
        }
        if let Some(v) = self.margin_top {
            let _ = write!(key, "mt={v};");
        }
        if let Some(v) = self.margin_bottom {
            let _ = write!(key, "mb={v};");
        }
        if let Some(v) = self.margin_left {
            let _ = write!(key, "ml={v};");
        }
        if let Some(v) = self.margin_right {
            let _ = write!(key, "mr={v};");
        }
        if let Some((r, g, b)) = self.fill {
            let _ = write!(key, "fill={r},{g},{b};");
        }
        if let Some(grad) = &self.fill_gradient {
            let _ = write!(key, "grad={};", grad.name());
        }
        if self.fill_none {
            key.push_str("fillnone;");
        }
        if let Some(((r, g, b), w)) = self.stroke {
            let _ = write!(key, "stroke={r},{g},{b},{w};");
        }
        if let Some(dash) = &self.stroke_dash {
            let _ = write!(key, "dash={};", dash.name());
        }
        if self.stroke_none {
            key.push_str("strokenone;");
        }
        if let Some(v) = self.horizontal_pos {
            let _ = write!(key, "hpos={v};");
        }
        if let Some(v) = self.vertical_pos {
            let _ = write!(key, "vpos={v};");
        }
        if let Some(v) = self.horizontal_rel {
            let _ = write!(key, "hrel={v};");
        }
        if let Some(v) = self.vertical_rel {
            let _ = write!(key, "vrel={v};");
        }
        if self.mirror_h {
            key.push_str("mirh;");
        }
        if self.mirror_v {
            key.push_str("mirv;");
        }
        if let Some(((r, g, b), w)) = self.border {
            let _ = write!(key, "border={r},{g},{b},{w};");
        }
        format!("gr{:016x}", font_family_hash(&key))
    }
}

fn push_graphic_properties(
    xml: &mut String,
    style: &OdtGraphicStyle,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    if let Some(wrap) = style.wrap {
        push_bounded(xml, " style:wrap=\"", max_content_bytes)?;
        push_bounded(xml, wrap, max_content_bytes)?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    if let Some(run_through) = style.run_through {
        push_bounded(xml, " style:run-through=\"", max_content_bytes)?;
        push_bounded(xml, run_through, max_content_bytes)?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    for (attr, emu) in [
        ("fo:margin-top", style.margin_top),
        ("fo:margin-bottom", style.margin_bottom),
        ("fo:margin-left", style.margin_left),
        ("fo:margin-right", style.margin_right),
    ] {
        if let Some(emu) = emu {
            push_bounded(xml, " ", max_content_bytes)?;
            push_bounded(xml, attr, max_content_bytes)?;
            push_bounded(xml, "=\"", max_content_bytes)?;
            push_bounded(xml, &emu_to_cm(emu), max_content_bytes)?;
            push_bounded(xml, "\"", max_content_bytes)?;
        }
    }
    for (attr, value) in [
        ("style:horizontal-pos", style.horizontal_pos),
        ("style:vertical-pos", style.vertical_pos),
        ("style:horizontal-rel", style.horizontal_rel),
        ("style:vertical-rel", style.vertical_rel),
    ] {
        if let Some(value) = value {
            push_bounded(xml, " ", max_content_bytes)?;
            push_bounded(xml, attr, max_content_bytes)?;
            push_bounded(xml, "=\"", max_content_bytes)?;
            push_bounded(xml, value, max_content_bytes)?;
            push_bounded(xml, "\"", max_content_bytes)?;
        }
    }
    if let Some(gradient) = &style.fill_gradient {
        push_bounded(
            xml,
            " draw:fill=\"gradient\" draw:fill-gradient-name=\"",
            max_content_bytes,
        )?;
        push_bounded(xml, &gradient.name(), max_content_bytes)?;
        push_bounded(xml, "\"", max_content_bytes)?;
    } else if let Some((red, green, blue)) = style.fill {
        push_bounded(
            xml,
            " draw:fill=\"solid\" draw:fill-color=\"#",
            max_content_bytes,
        )?;
        push_bounded(
            xml,
            &format!("{red:02x}{green:02x}{blue:02x}"),
            max_content_bytes,
        )?;
        push_bounded(xml, "\"", max_content_bytes)?;
    } else if style.fill_none {
        push_bounded(xml, " draw:fill=\"none\"", max_content_bytes)?;
    }
    if let Some(((red, green, blue), width_emu)) = style.stroke {
        if let Some(dash) = &style.stroke_dash {
            push_bounded(
                xml,
                " draw:stroke=\"dash\" draw:stroke-dash=\"",
                max_content_bytes,
            )?;
            push_bounded(xml, &dash.name(), max_content_bytes)?;
            push_bounded(xml, "\" svg:stroke-width=\"", max_content_bytes)?;
        } else {
            push_bounded(
                xml,
                " draw:stroke=\"solid\" svg:stroke-width=\"",
                max_content_bytes,
            )?;
        }
        push_bounded(xml, &emu_to_cm(width_emu), max_content_bytes)?;
        push_bounded(xml, "\" svg:stroke-color=\"#", max_content_bytes)?;
        push_bounded(
            xml,
            &format!("{red:02x}{green:02x}{blue:02x}"),
            max_content_bytes,
        )?;
        push_bounded(xml, "\"", max_content_bytes)?;
    } else if style.stroke_none {
        push_bounded(xml, " draw:stroke=\"none\"", max_content_bytes)?;
    }
    if let Some(((red, green, blue), width_emu)) = style.border {
        push_bounded(xml, " fo:border=\"", max_content_bytes)?;
        push_bounded(xml, &emu_to_cm(width_emu), max_content_bytes)?;
        push_bounded(xml, " solid #", max_content_bytes)?;
        push_bounded(
            xml,
            &format!("{red:02x}{green:02x}{blue:02x}"),
            max_content_bytes,
        )?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    if style.mirror_h || style.mirror_v {
        push_bounded(xml, " draw:mirror=\"", max_content_bytes)?;
        let value = match (style.mirror_h, style.mirror_v) {
            (true, true) => "horizontal vertical",
            (true, false) => "horizontal",
            (false, true) => "vertical",
            (false, false) => "",
        };
        push_bounded(xml, value, max_content_bytes)?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct OdtRowStyle {
    height_twips: Option<u32>,
    exact: bool,
}

impl OdtRowStyle {
    fn from_height(height: &RowHeight) -> Self {
        match (height.value_twips, height.rule) {
            (Some(twips), Some(HeightRule::Exact)) => Self {
                height_twips: Some(twips),
                exact: true,
            },
            (Some(twips), Some(HeightRule::AtLeast)) => Self {
                height_twips: Some(twips),
                exact: false,
            },
            _ => Self::default(),
        }
    }

    fn is_empty(&self) -> bool {
        self.height_twips.is_none()
    }

    fn name(&self) -> String {
        match self.height_twips {
            Some(twips) => format!("ro{}{twips}", if self.exact { 'e' } else { 'm' }),
            None => "ro".to_owned(),
        }
    }
}

fn push_row_properties(
    xml: &mut String,
    style: &OdtRowStyle,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    if let Some(twips) = style.height_twips {
        let attr = if style.exact {
            " style:row-height=\""
        } else {
            " style:min-row-height=\""
        };
        push_bounded(xml, attr, max_content_bytes)?;
        push_bounded(
            xml,
            &twips_to_pt(i32::try_from(twips).unwrap_or(0)),
            max_content_bytes,
        )?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct OdtTableStyle {
    align: Option<OdtTableAlign>,
    width_twips: Option<i32>,
    rel_width_pct50: Option<i32>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum OdtTableAlign {
    Left,
    Center,
    Right,
}

impl OdtTableAlign {
    const fn value(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }

    const fn code(self) -> &'static str {
        match self {
            Self::Left => "l",
            Self::Center => "c",
            Self::Right => "r",
        }
    }

    fn from_alignment(alignment: Alignment) -> Option<Self> {
        match alignment {
            Alignment::Start => Some(Self::Left),
            Alignment::Center => Some(Self::Center),
            Alignment::End => Some(Self::Right),
            Alignment::Justify => None,
        }
    }
}

impl OdtTableStyle {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    fn name(&self) -> String {
        let mut name = String::from("tb");
        if let Some(align) = self.align {
            name.push_str("_a");
            name.push_str(align.code());
        }
        if let Some(twips) = self.width_twips {
            name.push_str(&format!("_w{twips}"));
        }
        if let Some(pct50) = self.rel_width_pct50 {
            name.push_str(&format!("_r{pct50}"));
        }
        name
    }
}

fn push_table_properties(
    xml: &mut String,
    style: &OdtTableStyle,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    if let Some(align) = style.align {
        push_bounded(xml, " table:align=\"", max_content_bytes)?;
        push_bounded(xml, align.value(), max_content_bytes)?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    if let Some(twips) = style.width_twips {
        push_bounded(xml, " style:width=\"", max_content_bytes)?;
        push_bounded(xml, &twips_to_pt(twips), max_content_bytes)?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    if let Some(pct50) = style.rel_width_pct50 {
        push_bounded(xml, " style:rel-width=\"", max_content_bytes)?;
        push_bounded(xml, &((pct50 + 25) / 50).to_string(), max_content_bytes)?;
        push_bounded(xml, "%\"", max_content_bytes)?;
    }
    Ok(())
}

fn column_style_name(twips: i32) -> String {
    if twips < 0 {
        format!("co_n{}", twips.unsigned_abs())
    } else {
        format!("co{twips}")
    }
}

fn twips_to_pt(twips: i32) -> String {
    let sign = if twips < 0 { "-" } else { "" };
    let abs = twips.unsigned_abs();
    let whole = abs / 20;
    let hundredths = (abs % 20) * 5;
    if hundredths == 0 {
        format!("{sign}{whole}pt")
    } else if hundredths.is_multiple_of(10) {
        format!("{sign}{whole}.{}pt", hundredths / 10)
    } else {
        format!("{sign}{whole}.{hundredths:02}pt")
    }
}

const RUN_STYLE_PREFIX: &str = "T_";

#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct OdtRunStyle {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    color: Option<(u8, u8, u8)>,
    size_half_points: Option<u32>,
    font_family: Option<String>,
    super_sub: Option<bool>,
    all_caps: Option<bool>,
    small_caps: Option<bool>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum OdtListLabel {
    Bullet(String),
    Number {
        format: &'static str,
        prefix: String,
        suffix: String,
    },
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct OdtListLevel {
    level: u8,
    start: u16,
    label: OdtListLabel,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OdtListStyle {
    name: String,
    levels: BTreeMap<u8, OdtListLevel>,
}

#[derive(Clone, Copy)]
struct ActiveVerticalMerge {
    anchor: (usize, usize),
    span: u32,
}

#[derive(Default)]
struct TableMergeAnalysis {
    row_spans: BTreeMap<(usize, usize), usize>,
    continuations: BTreeSet<(usize, usize)>,
}

impl OdtRunStyle {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    fn name(&self) -> String {
        let mut name = format!(
            "{RUN_STYLE_PREFIX}b{}_i{}_u{}_s{}_c{}_z{}",
            tri_state(self.bold),
            tri_state(self.italic),
            tri_state(self.underline),
            tri_state(self.strike),
            self.color
                .map(|(red, green, blue)| format!("{red:02x}{green:02x}{blue:02x}"))
                .unwrap_or_else(|| "n".to_owned()),
            self.size_half_points
                .map(|size| size.to_string())
                .unwrap_or_else(|| "n".to_owned()),
        );
        if let Some(family) = &self.font_family {
            name.push_str(&format!("_f{:016x}", font_family_hash(family)));
        }
        if let Some(super_sub) = self.super_sub {
            name.push_str(if super_sub { "_pu" } else { "_pd" });
        }
        if let Some(all_caps) = self.all_caps {
            name.push_str(if all_caps { "_a1" } else { "_a0" });
        }
        if let Some(small_caps) = self.small_caps {
            name.push_str(if small_caps { "_k1" } else { "_k0" });
        }
        name
    }
}

fn font_family_hash(value: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in value.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

const fn tri_state(value: Option<bool>) -> &'static str {
    match value {
        None => "n",
        Some(false) => "0",
        Some(true) => "1",
    }
}

fn split_run_properties(properties: &RunProperties) -> (OdtRunStyle, RunProperties) {
    let mut remainder = properties.clone();
    let mut style = OdtRunStyle {
        bold: remainder.bold.take(),
        italic: remainder.italic.take(),
        underline: remainder.underline.take(),
        strike: remainder.strike.take(),
        size_half_points: remainder.size_half_points.take(),
        ..OdtRunStyle::default()
    };
    if let Some(Color::Rgb(color)) = remainder.color {
        style.color = Some((color.r, color.g, color.b));
        remainder.color = None;
    }
    if let Some(FontRef::Named(name)) = &remainder.font_ref
        && is_representable(&name.name)
    {
        style.font_family = Some(name.name.clone());
        remainder.font_ref = None;
    }
    match remainder.vertical_alignment {
        Some(VerticalAlignment::Superscript) => {
            style.super_sub = Some(true);
            remainder.vertical_alignment = None;
        }
        Some(VerticalAlignment::Subscript) => {
            style.super_sub = Some(false);
            remainder.vertical_alignment = None;
        }
        _ => {}
    }
    style.all_caps = remainder.all_caps.take();
    style.small_caps = remainder.small_caps.take();
    remainder.style_ref = None;
    (style, remainder)
}

fn split_paragraph_properties(remainder: &mut ParagraphProperties) -> OdtParagraphStyle {
    let mut style = OdtParagraphStyle {
        alignment: remainder.alignment.take().map(OdtParagraphAlignment::from),
        ..OdtParagraphStyle::default()
    };
    if let Some(indent) = remainder.indentation.take() {
        style.margin_left_twips = indent.start_twips;
        style.margin_right_twips = indent.end_twips;
        let hanging_indent = indent.hanging_twips.and_then(i32::checked_neg);
        style.text_indent_twips = indent.first_line_twips.or(hanging_indent);
        let hanging_dropped = if indent.first_line_twips.is_some() || hanging_indent.is_none() {
            indent.hanging_twips
        } else {
            None
        };
        let leftover = Indentation {
            start_twips: None,
            end_twips: None,
            first_line_twips: None,
            hanging_twips: hanging_dropped,
        };
        if leftover != Indentation::default() {
            remainder.indentation = Some(leftover);
        }
    }
    if let Some(spacing) = remainder.spacing.take() {
        style.margin_top_twips = spacing.before_twips;
        style.margin_bottom_twips = spacing.after_twips;
        style.line_percent = spacing.line_percent;
        let leftover = Spacing {
            before_twips: None,
            after_twips: None,
            line_percent: None,
            ..spacing
        };
        if leftover != Spacing::default() {
            remainder.spacing = Some(leftover);
        }
    }
    style.keep_next = std::mem::take(&mut remainder.keep_next);
    style.keep_together = std::mem::take(&mut remainder.keep_lines);
    style.break_before = std::mem::take(&mut remainder.page_break_before);
    style
}

#[derive(Default)]
struct AutomaticStyles {
    paragraph: BTreeSet<OdtParagraphStyle>,
    run: BTreeSet<OdtRunStyle>,
    column: BTreeSet<i32>,
    cell: BTreeSet<OdtCellStyle>,
    row: BTreeSet<OdtRowStyle>,
    table: BTreeSet<OdtTableStyle>,
    graphic: BTreeSet<OdtGraphicStyle>,
    lists: BTreeSet<NumberingInstanceId>,
}

struct Writer {
    xml: String,
    body_styles: AutomaticStyles,
    master_styles: AutomaticStyles,
    master_page: bool,
    gradient_defs: BTreeSet<OdtGradientDef>,
    dash_defs: BTreeSet<OdtDashDef>,
    list_styles: BTreeMap<NumberingInstanceId, OdtListStyle>,
    emitted_lists: BTreeSet<NumberingInstanceId>,
    footnotes: BTreeMap<NoteId, Note>,
    endnotes: BTreeMap<NoteId, Note>,
    comments: BTreeMap<CommentId, Comment>,
    toc_count: usize,
    emitted_toc_names: BTreeSet<String>,
    revision_change_ids: BTreeMap<NodeId, String>,
    revision_regions: Vec<RevisionRegion>,
    used_change_ids: BTreeSet<String>,
    revision_mint: usize,
    form_field_ids: BTreeMap<NodeId, String>,
    form_controls: Vec<(String, Option<String>, FormControlOut)>,
    form_mint: usize,
    emitted_footnotes: BTreeSet<NoteId>,
    emitted_endnotes: BTreeSet<NoteId>,
    footnote_occurrences: BTreeMap<NoteId, usize>,
    endnote_occurrences: BTreeMap<NoteId, usize>,
    limits: OdfExportLimits,
    blocks: usize,
    inlines: usize,
    table_rows: usize,
    table_cells: usize,
    notes: usize,
    note_depth: usize,
    text_bytes: usize,
    paragraphs_written: usize,
    available_media: BTreeMap<MediaId, String>,
    drawing_namespaces_available: bool,
    bookmarks: BTreeMap<BookmarkId, String>,
    named_styles: BTreeMap<StyleId, String>,
    named_paragraph_styles: BTreeMap<StyleId, String>,
    reporter: Reporter,
}

impl Writer {
    fn new(limits: OdfExportLimits) -> Result<Self, OdfError> {
        let mut writer = Self {
            xml: String::new(),
            body_styles: AutomaticStyles::default(),
            master_styles: AutomaticStyles::default(),
            master_page: false,
            gradient_defs: BTreeSet::new(),
            dash_defs: BTreeSet::new(),
            list_styles: BTreeMap::new(),
            emitted_lists: BTreeSet::new(),
            footnotes: BTreeMap::new(),
            endnotes: BTreeMap::new(),
            comments: BTreeMap::new(),
            toc_count: 0,
            emitted_toc_names: BTreeSet::new(),
            revision_change_ids: BTreeMap::new(),
            revision_regions: Vec::new(),
            used_change_ids: BTreeSet::new(),
            revision_mint: 0,
            form_field_ids: BTreeMap::new(),
            form_controls: Vec::new(),
            form_mint: 0,
            emitted_footnotes: BTreeSet::new(),
            emitted_endnotes: BTreeSet::new(),
            footnote_occurrences: BTreeMap::new(),
            endnote_occurrences: BTreeMap::new(),
            limits,
            blocks: 0,
            inlines: 0,
            table_rows: 0,
            table_cells: 0,
            notes: 0,
            note_depth: 0,
            text_bytes: 0,
            paragraphs_written: 0,
            available_media: BTreeMap::new(),
            drawing_namespaces_available: false,
            bookmarks: BTreeMap::new(),
            named_styles: BTreeMap::new(),
            named_paragraph_styles: BTreeMap::new(),
            reporter: Reporter::new(limits.max_report_features),
        };
        writer.push(BODY_PREFIX)?;
        Ok(writer)
    }

    fn styles(&mut self) -> &mut AutomaticStyles {
        if self.master_page {
            &mut self.master_styles
        } else {
            &mut self.body_styles
        }
    }

    fn register_bookmarks(&mut self, definitions: &Definitions) {
        self.bookmarks.extend(
            definitions
                .bookmarks
                .iter()
                .map(|(id, bookmark)| (*id, bookmark.name.clone())),
        );
    }

    fn register_named_styles(&mut self, definitions: &Definitions) {
        self.named_styles = assign_named_style_names(
            definitions,
            StyleKind::Character,
            |name| name.starts_with(RUN_STYLE_PREFIX),
            "Char",
        );
        self.named_paragraph_styles = assign_named_style_names(
            definitions,
            StyleKind::Paragraph,
            is_automatic_paragraph_style_name,
            "Para",
        );
    }

    fn register_numbering(&mut self, definitions: &Definitions) {
        for (instance_id, instance) in definitions.numbering.iter() {
            let Some(abstract_numbering) =
                definitions.abstract_numbering.get(&instance.abstract_ref)
            else {
                continue;
            };
            let overrides = instance
                .overrides
                .iter()
                .filter_map(|value| value.start.map(|start| (value.level, start)))
                .collect::<BTreeMap<_, _>>();
            let mut levels = BTreeMap::new();
            let mut supported = true;
            for level in &abstract_numbering.levels {
                if level.picture_bullet.is_some() {
                    self.reporter
                        .record("odt.export.picture_bullet", ModelOutcome::Omitted);
                }
                let label = match odt_list_label(
                    level.level,
                    level.num_fmt.as_ref(),
                    level.lvl_text.as_deref(),
                ) {
                    Some(label) => label,
                    None => {
                        supported = false;
                        self.reporter
                            .record("odt.export.list_label", ModelOutcome::Omitted);
                        continue;
                    }
                };
                if level
                    .lvl_jc
                    .is_some_and(|value| value != LevelJustification::Start)
                    || level.suff.is_some_and(|value| value != LevelSuffix::Tab)
                    || level.is_lgl
                    || level.paragraph_properties.is_some()
                    || level.run_properties.is_some()
                    || level.style_ref.is_some()
                {
                    self.reporter
                        .record("odt.export.list_level_properties", ModelOutcome::Omitted);
                }
                levels.insert(
                    level.level,
                    OdtListLevel {
                        level: level.level,
                        start: overrides.get(&level.level).copied().unwrap_or(level.start),
                        label,
                    },
                );
            }
            if supported && !levels.is_empty() {
                let name = odt_list_style_name(&levels);
                self.list_styles
                    .insert(*instance_id, OdtListStyle { name, levels });
            }
        }
    }

    fn register_notes(&mut self, definitions: &Definitions) {
        self.footnotes.extend(
            definitions
                .footnotes
                .iter()
                .map(|(id, note)| (*id, note.clone())),
        );
        self.endnotes.extend(
            definitions
                .endnotes
                .iter()
                .map(|(id, note)| (*id, note.clone())),
        );
        self.comments.extend(
            definitions
                .comments
                .iter()
                .map(|(id, comment)| (*id, comment.clone())),
        );
    }

    fn register_revisions(&mut self, document: &Document) {
        self.collect_revisions_in_blocks(document.body());
        let definitions = document.definitions();
        for (_, note) in definitions.footnotes.iter() {
            self.collect_revisions_in_blocks(&note.blocks);
        }
        for (_, note) in definitions.endnotes.iter() {
            self.collect_revisions_in_blocks(&note.blocks);
        }
        for (_, comment) in definitions.comments.iter() {
            self.collect_revisions_in_blocks(&comment.blocks);
        }
    }

    fn collect_revisions_in_blocks(&mut self, blocks: &[BlockNode]) {
        for block in blocks {
            match block {
                BlockNode::Paragraph(paragraph) => {
                    self.collect_revisions_in_inlines(&paragraph.inlines);
                }
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            self.collect_revisions_in_blocks(&cell.blocks);
                        }
                    }
                }
                BlockNode::Sdt(sdt) => self.collect_revisions_in_blocks(&sdt.blocks),
                BlockNode::AltChunk(_) => {}
            }
        }
    }

    fn collect_revisions_in_inlines(&mut self, inlines: &[InlineNode]) {
        for inline in inlines {
            match inline {
                InlineNode::Revision(revision) => match revision.kind {
                    RevisionKind::Insertion => {
                        self.assign_revision(revision, None);
                        self.collect_revisions_in_inlines(&revision.inlines);
                    }
                    RevisionKind::Deletion => {
                        let budget = self.limits.max_recursion_depth;
                        let deleted =
                            flatten_inline_text(&revision.inlines, &mut self.reporter, budget);
                        if deleted.is_empty() {
                            self.reporter
                                .record("odt.export.deleted_revision", ModelOutcome::Omitted);
                        } else {
                            self.assign_revision(revision, Some(deleted));
                        }
                    }
                    _ => self.collect_revisions_in_inlines(&revision.inlines),
                },
                InlineNode::Hyperlink(link) => self.collect_revisions_in_inlines(&link.inlines),
                InlineNode::Sdt(sdt) => self.collect_revisions_in_inlines(&sdt.inlines),
                InlineNode::TextBox(text_box) => {
                    self.collect_revisions_in_blocks(&text_box.blocks);
                }
                InlineNode::Field(field) => {
                    let minted_form = field.form.is_some();
                    if minted_form {
                        self.assign_form_field(field);
                    } else if field_projects_inlines(field) {
                        self.collect_revisions_in_inlines(&field.inlines);
                    }
                }
                _ => {}
            }
        }
    }

    fn assign_revision(&mut self, revision: &Revision, deleted_text: Option<String>) {
        if self.revision_change_ids.contains_key(&revision.id) {
            return;
        }
        let change_id = match &revision.revision_id {
            Some(id) if is_ncname(id) && !self.used_change_ids.contains(id) => id.clone(),
            _ => loop {
                self.revision_mint += 1;
                let candidate = format!("ct{}", self.revision_mint);
                if !self.used_change_ids.contains(&candidate) {
                    break candidate;
                }
            },
        };
        self.used_change_ids.insert(change_id.clone());
        self.revision_change_ids
            .insert(revision.id, change_id.clone());
        debug_assert_eq!(
            deleted_text.is_some(),
            revision.kind == RevisionKind::Deletion,
            "a deletion carries its flattened region text; nothing else does"
        );
        self.revision_regions.push(RevisionRegion {
            change_id,
            author: revision.author.clone(),
            date: revision.date.clone(),
            deleted_text,
        });
    }

    fn write_tracked_changes(&mut self) -> Result<(), OdfError> {
        if self.revision_regions.is_empty() {
            return Ok(());
        }
        self.push("<text:tracked-changes xmlns:dc=\"http://purl.org/dc/elements/1.1/\">")?;
        let regions = std::mem::take(&mut self.revision_regions);
        for region in &regions {
            self.push("<text:changed-region text:id=\"")?;
            push_escaped_attribute(
                &mut self.xml,
                &region.change_id,
                self.limits.max_content_bytes,
            )?;
            let deletion = region.deleted_text.is_some();
            self.push(if deletion {
                "\"><text:deletion><office:change-info>"
            } else {
                "\"><text:insertion><office:change-info>"
            })?;
            if let Some(author) = &region.author
                && is_representable(author)
            {
                self.push("<dc:creator>")?;
                self.write_pcdata(author)?;
                self.push("</dc:creator>")?;
            }
            if let Some(date) = &region.date
                && is_representable(date)
            {
                self.push("<dc:date>")?;
                self.write_pcdata(date)?;
                self.push("</dc:date>")?;
            }
            self.push("</office:change-info>")?;
            if let Some(deleted) = &region.deleted_text {
                self.push("<text:p>")?;
                self.write_text(deleted)?;
                self.push("</text:p></text:deletion></text:changed-region>")?;
            } else {
                self.push("</text:insertion></text:changed-region>")?;
            }
        }
        self.revision_regions = regions;
        self.push("</text:tracked-changes>")
    }

    fn assign_form_field(&mut self, field: &Field) {
        let Some(form) = &field.form else {
            return;
        };
        let out = match &form.kind {
            FormFieldKind::TextInput(_) => FormControlOut::Text,
            FormFieldKind::CheckBox(checkbox) => FormControlOut::CheckBox(checkbox.checked),
            FormFieldKind::DropDown(list) => FormControlOut::DropDown(list.entries.clone()),
        };
        if self.form_field_ids.contains_key(&field.id) {
            return;
        }
        self.form_mint += 1;
        let form_id = format!("ctrl{}", self.form_mint);
        self.form_field_ids.insert(field.id, form_id.clone());
        self.form_controls.push((form_id, form.name.clone(), out));
    }

    fn write_forms(&mut self) -> Result<(), OdfError> {
        if self.form_controls.is_empty() {
            return Ok(());
        }
        self.push(
            "<office:forms xmlns:form=\"urn:oasis:names:tc:opendocument:xmlns:form:1.0\"><form:form form:name=\"Standard\">",
        )?;
        let controls = std::mem::take(&mut self.form_controls);
        for (form_id, name, kind) in &controls {
            self.push(match kind {
                FormControlOut::Text => "<form:text form:id=\"",
                FormControlOut::CheckBox(_) => "<form:checkbox form:id=\"",
                FormControlOut::DropDown(_) => "<form:listbox form:id=\"",
            })?;
            push_escaped_attribute(&mut self.xml, form_id, self.limits.max_content_bytes)?;
            self.push("\"")?;
            if let Some(name) = name
                && is_representable(name)
            {
                self.push(" form:name=\"")?;
                push_escaped_attribute(&mut self.xml, name, self.limits.max_content_bytes)?;
                self.push("\"")?;
            }
            match kind {
                FormControlOut::Text => self.push("/>")?,
                FormControlOut::CheckBox(checked) => {
                    if let Some(checked) = checked {
                        self.push(" form:current-state=\"")?;
                        self.push(if *checked { "checked" } else { "unchecked" })?;
                        self.push("\"")?;
                    }
                    self.push("/>")?;
                }
                FormControlOut::DropDown(entries) => {
                    self.push(">")?;
                    for entry in entries {
                        if is_representable(entry) {
                            self.push("<form:option form:label=\"")?;
                            push_escaped_attribute(
                                &mut self.xml,
                                entry,
                                self.limits.max_content_bytes,
                            )?;
                            self.push("\"/>")?;
                        }
                    }
                    self.push("</form:listbox>")?;
                }
            }
        }
        self.form_controls = controls;
        self.push("</form:form></office:forms>")
    }

    fn push(&mut self, value: &str) -> Result<(), OdfError> {
        let observed = self
            .xml
            .len()
            .checked_add(value.len())
            .ok_or(OdfError::LimitExceeded {
                limit: "odt_export_content_bytes",
                observed: usize::MAX,
                allowed: self.limits.max_content_bytes,
            })?;
        enforce(
            "odt_export_content_bytes",
            observed,
            self.limits.max_content_bytes,
        )?;
        self.xml.push_str(value);
        Ok(())
    }

    fn visit_block(&mut self) -> Result<(), OdfError> {
        self.blocks = checked_add(self.blocks, 1, "odt_export_blocks", self.limits.max_blocks)?;
        Ok(())
    }

    fn visit_inline(&mut self) -> Result<(), OdfError> {
        self.inlines = checked_add(
            self.inlines,
            1,
            "odt_export_inline_nodes",
            self.limits.max_inline_nodes,
        )?;
        Ok(())
    }

    fn check_depth(&self, depth: usize) -> Result<(), OdfError> {
        enforce(
            "odt_export_recursion_depth",
            depth,
            self.limits.max_recursion_depth,
        )
    }

    fn write_blocks(&mut self, blocks: &[BlockNode], depth: usize) -> Result<(), OdfError> {
        self.check_depth(depth)?;
        let mut index = 0_usize;
        while index < blocks.len() {
            if let BlockNode::Paragraph(paragraph) = &blocks[index]
                && let Some(numbering) = paragraph.properties.numbering
                && self.list_styles.contains_key(&numbering.instance)
            {
                let mut paragraphs = Vec::new();
                while let Some(BlockNode::Paragraph(paragraph)) = blocks.get(index) {
                    let Some(reference) = paragraph.properties.numbering else {
                        break;
                    };
                    if reference.instance != numbering.instance
                        || !self.list_styles.contains_key(&reference.instance)
                    {
                        break;
                    }
                    self.visit_block()?;
                    paragraphs.push(paragraph);
                    index += 1;
                }
                self.write_list(numbering.instance, &paragraphs, depth + 1)?;
                continue;
            }
            let block = &blocks[index];
            index += 1;
            self.visit_block()?;
            match block {
                BlockNode::Paragraph(paragraph) => {
                    self.write_paragraph(paragraph, depth + 1, false)?
                }
                BlockNode::Sdt(sdt) if is_toc_sdt(sdt) => {
                    if self.master_page {
                        self.reporter.record(
                            "odt.export.header_footer.table_of_content",
                            ModelOutcome::Degraded,
                        );
                        self.write_blocks(&sdt.blocks, depth + 1)?;
                    } else {
                        self.write_toc(sdt, depth + 1)?;
                    }
                }
                BlockNode::Sdt(sdt) => {
                    self.reporter
                        .record("odt.export.block_content_control", ModelOutcome::Degraded);
                    self.write_blocks(&sdt.blocks, depth + 1)?;
                }
                BlockNode::Table(table) => self.write_table(table, depth + 1)?,
                BlockNode::AltChunk(_) => self
                    .reporter
                    .record("odt.export.alt_chunk", ModelOutcome::Omitted),
            }
        }
        Ok(())
    }

    fn write_table(&mut self, table: &Table, depth: usize) -> Result<(), OdfError> {
        self.check_depth(depth)?;
        self.table_rows = checked_add(
            self.table_rows,
            table.rows.len(),
            "odt_export_table_rows",
            self.limits.max_table_rows,
        )?;
        let mut columns = table.grid.len();
        for row in &table.rows {
            self.table_cells = checked_add(
                self.table_cells,
                row.cells.len(),
                "odt_export_table_cells",
                self.limits.max_table_cells,
            )?;
            columns = columns.max(table_row_width(row)?);
        }
        enforce(
            "odt_export_table_columns",
            columns,
            self.limits.max_table_columns,
        )?;
        if table.grid.len() != columns {
            self.reporter
                .record("odt.export.table_grid", ModelOutcome::Degraded);
        }
        if table.grid_change.is_some() {
            self.reporter
                .record("odt.export.table_grid_change", ModelOutcome::Omitted);
        }
        let mut table_remainder = table.properties.clone();
        let mut table_style = OdtTableStyle::default();
        if let Some(align) = table_remainder
            .alignment
            .and_then(OdtTableAlign::from_alignment)
        {
            table_style.align = Some(align);
            table_remainder.alignment = None;
        }
        match table_remainder.width.take() {
            Some(TableWidth {
                value,
                width_type: WidthType::Dxa,
            }) => table_style.width_twips = Some(value),
            Some(TableWidth {
                value,
                width_type: WidthType::Pct,
            }) => {
                table_style.rel_width_pct50 = Some(value);
                if value % 50 != 0 {
                    self.reporter
                        .record("odt.export.table_properties", ModelOutcome::Omitted);
                }
            }
            other => table_remainder.width = other,
        }
        if table_remainder != Default::default() {
            self.reporter
                .record("odt.export.table_properties", ModelOutcome::Omitted);
        }
        let table_style_name = (!table_style.is_empty()).then(|| {
            let name = table_style.name();
            self.styles().table.insert(table_style);
            name
        });

        let merges = analyze_table_merges(table)?;
        if let Some(name) = &table_style_name {
            self.push("<table:table table:style-name=\"")?;
            self.push(name)?;
            self.push("\">")?;
        } else {
            self.push("<table:table>")?;
        }
        let widths: Vec<Option<i32>> = (0..columns)
            .map(|index| table.grid.get(index).and_then(|column| column.width_twips))
            .collect();
        if widths.iter().all(Option::is_none) {
            self.push("<table:table-column")?;
            if columns > 1 {
                self.push(" table:number-columns-repeated=\"")?;
                self.push(&columns.to_string())?;
                self.push("\"")?;
            }
            self.push("/>")?;
        } else {
            let mut index = 0;
            while index < columns {
                let width = widths[index];
                let mut run = 1;
                while index + run < columns && widths[index + run] == width {
                    run += 1;
                }
                self.push("<table:table-column")?;
                if let Some(width) = width {
                    self.styles().column.insert(width);
                    self.push(" table:style-name=\"")?;
                    self.push(&column_style_name(width))?;
                    self.push("\"")?;
                }
                if run > 1 {
                    self.push(" table:number-columns-repeated=\"")?;
                    self.push(&run.to_string())?;
                    self.push("\"")?;
                }
                self.push("/>")?;
                index += run;
            }
        }

        let header_rows = table
            .rows
            .iter()
            .take_while(|row| row.properties.header)
            .count();
        if header_rows != 0 {
            self.push("<table:table-header-rows>")?;
        }
        for (row_index, row) in table.rows.iter().enumerate() {
            if row_index == header_rows && header_rows != 0 {
                self.push("</table:table-header-rows>")?;
            }
            let header_mapped = row_index < header_rows;
            let mut remainder = row.properties.clone();
            remainder.header = false;
            if !OdtRowStyle::from_height(&row.properties.height).is_empty() {
                remainder.height = RowHeight::default();
            }
            if remainder != TableRowProperties::default()
                || (row.properties.header && !header_mapped)
            {
                self.reporter
                    .record("odt.export.table_row_properties", ModelOutcome::Omitted);
            }
            self.write_table_row(table, row_index, &merges, depth + 1)?;
        }
        if header_rows == table.rows.len() {
            self.push("</table:table-header-rows>")?;
        }
        self.push("</table:table>")
    }

    fn write_table_row(
        &mut self,
        table: &Table,
        row_index: usize,
        merges: &TableMergeAnalysis,
        depth: usize,
    ) -> Result<(), OdfError> {
        self.check_depth(depth)?;
        let row = &table.rows[row_index];
        let row_style = OdtRowStyle::from_height(&row.properties.height);
        if row_style.is_empty() {
            self.push("<table:table-row>")?;
        } else {
            let name = row_style.name();
            self.styles().row.insert(row_style);
            self.push("<table:table-row table:style-name=\"")?;
            self.push(&name)?;
            self.push("\">")?;
        }
        for (cell_index, cell) in row.cells.iter().enumerate() {
            let coordinate = (row_index, cell_index);
            let span = cell.properties.grid_span.unwrap_or(1);
            if cell.properties.grid_span == Some(1) {
                self.reporter
                    .record("odt.export.table_cell_properties", ModelOutcome::Degraded);
            }
            if cell.properties.vertical_merge == Some(VerticalMerge::Continue)
                && merges.continuations.contains(&coordinate)
            {
                let mut remainder = cell.properties.clone();
                remainder.grid_span = None;
                remainder.vertical_merge = None;
                if remainder != TableCellProperties::default() {
                    self.reporter
                        .record("odt.export.table_cell_properties", ModelOutcome::Omitted);
                }
                for _ in 0..span {
                    self.push("<table:covered-table-cell/>")?;
                }
                continue;
            }

            let mut remainder = cell.properties.clone();
            remainder.grid_span = None;
            remainder.vertical_merge = None;
            let mut cell_style = OdtCellStyle::default();
            if let Some(fill) = remainder.shading.fill {
                cell_style.fill = Some((fill.r, fill.g, fill.b));
                remainder.shading.fill = None;
            }
            if let Some(valign) = remainder.vertical_alignment {
                cell_style.vertical_align = Some(valign.into());
                remainder.vertical_alignment = None;
            }
            cell_style.borders.top = take_representable_border(&mut remainder.borders.top);
            cell_style.borders.left = take_representable_border(&mut remainder.borders.start);
            cell_style.borders.bottom = take_representable_border(&mut remainder.borders.bottom);
            cell_style.borders.right = take_representable_border(&mut remainder.borders.end);
            cell_style.margins = OdtCellMargins::from_model(&remainder.margins);
            remainder.margins = CellMargins::default();
            if remainder != TableCellProperties::default() {
                self.reporter
                    .record("odt.export.table_cell_properties", ModelOutcome::Omitted);
            }
            let cell_style_name = (!cell_style.is_empty()).then(|| {
                let name = cell_style.name();
                self.styles().cell.insert(cell_style);
                name
            });

            let row_span = merges.row_spans.get(&coordinate).copied().unwrap_or(1);
            if matches!(
                cell.properties.vertical_merge,
                Some(VerticalMerge::Continue)
            ) || (cell.properties.vertical_merge == Some(VerticalMerge::Restart)
                && row_span == 1)
            {
                self.reporter
                    .record("odt.export.table_merge", ModelOutcome::Degraded);
            }

            self.push("<table:table-cell")?;
            if let Some(name) = &cell_style_name {
                self.push(" table:style-name=\"")?;
                self.push(name)?;
                self.push("\"")?;
            }
            if span > 1 {
                self.push(" table:number-columns-spanned=\"")?;
                self.push(&span.to_string())?;
                self.push("\"")?;
            }
            if row_span > 1 {
                self.push(" table:number-rows-spanned=\"")?;
                self.push(&row_span.to_string())?;
                self.push("\"")?;
            }
            self.push(">")?;
            self.write_blocks(&cell.blocks, depth + 1)?;
            self.push("</table:table-cell>")?;
            for _ in 1..span {
                self.push("<table:covered-table-cell/>")?;
            }
        }
        self.push("</table:table-row>")
    }

    fn write_list(
        &mut self,
        instance: NumberingInstanceId,
        paragraphs: &[&Paragraph],
        depth: usize,
    ) -> Result<(), OdfError> {
        self.check_depth(depth)?;
        let style_name = self
            .list_styles
            .get(&instance)
            .map(|style| style.name.clone())
            .ok_or(OdfError::InvalidModel)?;
        let continued = !self.emitted_lists.insert(instance);
        self.styles().lists.insert(instance);
        let mut current_level = None::<u8>;
        for paragraph in paragraphs {
            let reference = paragraph
                .properties
                .numbering
                .ok_or(OdfError::InvalidModel)?;
            let target = reference.level;
            self.check_depth(depth + usize::from(target))?;
            match current_level {
                None => {
                    for level in 0..=target {
                        self.push("<text:list")?;
                        if level == 0 {
                            self.push(" text:style-name=\"")?;
                            self.push(&style_name)?;
                            self.push("\"")?;
                            if continued {
                                self.push(" text:continue-numbering=\"true\"")?;
                            }
                        }
                        self.push("><text:list-item>")?;
                    }
                }
                Some(current) if target == current => {
                    self.push("</text:list-item><text:list-item>")?;
                }
                Some(current) if target > current => {
                    for _ in current + 1..=target {
                        self.push("<text:list><text:list-item>")?;
                    }
                }
                Some(current) => {
                    for _ in target + 1..=current {
                        self.push("</text:list-item></text:list>")?;
                    }
                    self.push("</text:list-item><text:list-item>")?;
                }
            }
            self.write_paragraph(paragraph, depth + usize::from(target) + 1, true)?;
            current_level = Some(target);
        }
        if let Some(current) = current_level {
            for _ in 0..=current {
                self.push("</text:list-item></text:list>")?;
            }
        }
        Ok(())
    }

    fn write_paragraph(
        &mut self,
        paragraph: &Paragraph,
        depth: usize,
        numbering_mapped: bool,
    ) -> Result<(), OdfError> {
        self.check_depth(depth)?;
        self.paragraphs_written = self.paragraphs_written.saturating_add(1);
        let mut remainder = paragraph.properties.clone();
        let outline = remainder.outline_level.take();
        let named = remainder
            .style_ref
            .take()
            .and_then(|id| self.named_paragraph_styles.get(&id).cloned());
        if paragraph.properties.style_ref.is_some() && named.is_none() {
            self.reporter
                .record("odt.export.paragraph_style_ref", ModelOutcome::Omitted);
        }
        let style = split_paragraph_properties(&mut remainder);
        if remainder.numbering.take().is_some() && !numbering_mapped {
            self.reporter
                .record("odt.export.numbering", ModelOutcome::Omitted);
        }
        if remainder != ParagraphProperties::default() {
            self.reporter
                .record("odt.export.paragraph_properties", ModelOutcome::Omitted);
        }
        if named.is_some() && !style.is_empty() {
            self.reporter.record(
                "odt.export.paragraph_style_ref_with_direct",
                ModelOutcome::Degraded,
            );
        }
        let style_name = if let Some(name) = named {
            Some(name)
        } else if style.is_empty() {
            None
        } else {
            let name = style.name();
            self.styles().paragraph.insert(style);
            Some(name)
        };
        if let Some(level) = outline {
            self.push("<text:h text:outline-level=\"")?;
            self.push(&(u16::from(level) + 1).to_string())?;
            if let Some(name) = &style_name {
                self.push("\" text:style-name=\"")?;
                self.push(name)?;
            }
            self.push("\">")?;
        } else {
            self.push("<text:p")?;
            if let Some(name) = &style_name {
                self.push(" text:style-name=\"")?;
                self.push(name)?;
                self.push("\"")?;
            }
            self.push(">")?;
        }
        self.write_inlines(&paragraph.inlines, depth + 1)?;
        self.push(if outline.is_some() {
            "</text:h>"
        } else {
            "</text:p>"
        })
    }

    fn render_master_page(&mut self, document: &Document) -> Result<MasterPageXml, OdfError> {
        let mut parts = MasterPageXml::default();
        let Some(section) = document.definitions().sections.first() else {
            return Ok(parts);
        };
        for reference in &section.headers {
            match reference.kind {
                HeaderFooterKind::Default | HeaderFooterKind::Even => {
                    let Some(header_footer) =
                        document.definitions().headers.get(&reference.reference)
                    else {
                        continue;
                    };
                    let fragment = self.render_header_footer(&header_footer.blocks)?;
                    let slot = if matches!(reference.kind, HeaderFooterKind::Even) {
                        &mut parts.even_header
                    } else {
                        &mut parts.default_header
                    };
                    store_master_slot(slot, fragment, &mut self.reporter);
                }
                HeaderFooterKind::First => self.reporter.record(
                    "odt.export.header_footer.first_page",
                    ModelOutcome::Degraded,
                ),
            }
        }
        for reference in &section.footers {
            match reference.kind {
                HeaderFooterKind::Default | HeaderFooterKind::Even => {
                    let Some(header_footer) =
                        document.definitions().footers.get(&reference.reference)
                    else {
                        continue;
                    };
                    let fragment = self.render_header_footer(&header_footer.blocks)?;
                    let slot = if matches!(reference.kind, HeaderFooterKind::Even) {
                        &mut parts.even_footer
                    } else {
                        &mut parts.default_footer
                    };
                    store_master_slot(slot, fragment, &mut self.reporter);
                }
                HeaderFooterKind::First => self.reporter.record(
                    "odt.export.header_footer.first_page",
                    ModelOutcome::Degraded,
                ),
            }
        }
        Ok(parts)
    }

    fn render_header_footer(&mut self, blocks: &[BlockNode]) -> Result<String, OdfError> {
        let outer = std::mem::take(&mut self.xml);
        let outer_lists = std::mem::take(&mut self.emitted_lists);
        let was_master = std::mem::replace(&mut self.master_page, true);
        let result = self.write_blocks(blocks, 0);
        self.master_page = was_master;
        self.emitted_lists = outer_lists;
        let fragment = std::mem::replace(&mut self.xml, outer);
        result.map(|()| fragment)
    }

    fn write_inlines(&mut self, inlines: &[InlineNode], depth: usize) -> Result<(), OdfError> {
        self.check_depth(depth)?;
        for inline in inlines {
            self.visit_inline()?;
            match inline {
                InlineNode::Run(run) => {
                    let named = run
                        .properties
                        .style_ref
                        .and_then(|id| self.named_styles.get(&id).cloned());
                    if run.properties.style_ref.is_some() && named.is_none() {
                        self.reporter
                            .record("odt.export.run_style_ref", ModelOutcome::Omitted);
                    }
                    let (style, remainder) = split_run_properties(&run.properties);
                    if remainder != RunProperties::default() {
                        self.reporter
                            .record("odt.export.run_properties", ModelOutcome::Omitted);
                    }
                    if named.is_some() && !style.is_empty() {
                        self.reporter.record(
                            "odt.export.run_style_ref_with_direct",
                            ModelOutcome::Degraded,
                        );
                    }
                    let style_name = if let Some(name) = named {
                        Some(name)
                    } else if style.is_empty() {
                        None
                    } else {
                        let name = style.name();
                        self.styles().run.insert(style);
                        Some(name)
                    };
                    if let Some(name) = &style_name {
                        self.push("<text:span text:style-name=\"")?;
                        self.push(name)?;
                        self.push("\">")?;
                    }
                    self.write_text(&run.text)?;
                    if style_name.is_some() {
                        self.push("</text:span>")?;
                    }
                }
                InlineNode::Tab(_) => self.push("<text:tab/>")?,
                InlineNode::Break(node) => {
                    if node.kind != BreakKind::Line {
                        self.reporter
                            .record("odt.export.page_or_column_break", ModelOutcome::Degraded);
                    }
                    self.push("<text:line-break/>")?;
                }
                InlineNode::Hyperlink(link) => {
                    let href = match &link.target {
                        HyperlinkTarget::External(target) => match &target.anchor {
                            Some(anchor) => format!("{}#{anchor}", target.url),
                            None => target.url.clone(),
                        },
                        HyperlinkTarget::Internal(target) => format!("#{}", target.anchor),
                    };
                    let tooltip_ok = link.tooltip.as_deref().is_none_or(is_representable);
                    if crate::docs::odf::content::has_blocked_link_scheme(&href)
                        || !is_representable(&href)
                        || !tooltip_ok
                    {
                        self.reporter
                            .record("odt.export.hyperlink", ModelOutcome::Degraded);
                        self.write_inlines(&link.inlines, depth + 1)?;
                    } else {
                        let max = self.limits.max_content_bytes;
                        self.push("<text:a xlink:type=\"simple\" xlink:href=\"")?;
                        push_escaped_attribute(&mut self.xml, &href, max)?;
                        if let Some(tooltip) = &link.tooltip {
                            self.push("\" office:title=\"")?;
                            push_escaped_attribute(&mut self.xml, tooltip, max)?;
                        }
                        self.push("\">")?;
                        self.write_inlines(&link.inlines, depth + 1)?;
                        self.push("</text:a>")?;
                    }
                }
                InlineNode::Field(field) if self.master_page && field.form.is_some() => {
                    self.reporter.record(
                        "odt.export.header_footer.form_field",
                        ModelOutcome::Degraded,
                    );
                    self.write_inlines(&field.inlines, depth + 1)?;
                }
                InlineNode::Field(field) if self.form_field_ids.contains_key(&field.id) => {
                    let form_id = self.form_field_ids[&field.id].clone();
                    self.push(
                        "<draw:control xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" text:anchor-type=\"as-char\" draw:control=\"",
                    )?;
                    push_escaped_attribute(&mut self.xml, &form_id, self.limits.max_content_bytes)?;
                    self.push("\"/>")?;
                }
                InlineNode::Field(field) => match field.kind {
                    FieldKind::Page => self.push("<text:page-number/>")?,
                    FieldKind::NumPages => self.push("<text:page-count/>")?,
                    FieldKind::Date { .. } => self.push("<text:date/>")?,
                    FieldKind::Time { .. } => self.push("<text:time/>")?,
                    FieldKind::Ref { ref bookmark } if is_representable(bookmark) => {
                        self.push(
                            "<text:bookmark-ref text:reference-format=\"text\" text:ref-name=\"",
                        )?;
                        push_escaped_attribute(
                            &mut self.xml,
                            bookmark,
                            self.limits.max_content_bytes,
                        )?;
                        self.push("\"/>")?;
                    }
                    FieldKind::PageRef { ref bookmark } if is_representable(bookmark) => {
                        self.push(
                            "<text:bookmark-ref text:reference-format=\"page\" text:ref-name=\"",
                        )?;
                        push_escaped_attribute(
                            &mut self.xml,
                            bookmark,
                            self.limits.max_content_bytes,
                        )?;
                        self.push("\"/>")?;
                    }
                    FieldKind::Seq { ref name } if is_representable(name) => {
                        self.push("<text:sequence text:name=\"")?;
                        push_escaped_attribute(&mut self.xml, name, self.limits.max_content_bytes)?;
                        self.push("\"/>")?;
                    }
                    _ => {
                        self.reporter
                            .record("odt.export.field", ModelOutcome::Degraded);
                        self.write_inlines(&field.inlines, depth + 1)?;
                    }
                },
                InlineNode::Revision(revision) if self.master_page => {
                    let deleted = matches!(
                        revision.kind,
                        RevisionKind::Deletion | RevisionKind::MoveFrom
                    );
                    if deleted {
                        self.reporter.record(
                            "odt.export.header_footer.tracked_deletion",
                            ModelOutcome::Omitted,
                        );
                    } else {
                        self.reporter.record(
                            "odt.export.header_footer.tracked_insertion",
                            ModelOutcome::Degraded,
                        );
                        self.write_inlines(&revision.inlines, depth + 1)?;
                    }
                }
                InlineNode::Revision(revision) => {
                    if let Some(change_id) = self.revision_change_ids.get(&revision.id).cloned() {
                        if revision.kind == RevisionKind::Deletion {
                            self.push("<text:change text:change-id=\"")?;
                            push_escaped_attribute(
                                &mut self.xml,
                                &change_id,
                                self.limits.max_content_bytes,
                            )?;
                            self.push("\"/>")?;
                        } else {
                            self.push("<text:change-start text:change-id=\"")?;
                            push_escaped_attribute(
                                &mut self.xml,
                                &change_id,
                                self.limits.max_content_bytes,
                            )?;
                            self.push("\"/>")?;
                            self.write_inlines(&revision.inlines, depth + 1)?;
                            self.push("<text:change-end text:change-id=\"")?;
                            push_escaped_attribute(
                                &mut self.xml,
                                &change_id,
                                self.limits.max_content_bytes,
                            )?;
                            self.push("\"/>")?;
                        }
                    } else {
                        self.reporter
                            .record("odt.export.revision", ModelOutcome::Degraded);
                        if matches!(
                            revision.kind,
                            RevisionKind::Insertion | RevisionKind::MoveTo
                        ) {
                            self.write_inlines(&revision.inlines, depth + 1)?;
                        }
                    }
                }
                InlineNode::Sdt(sdt) => {
                    self.reporter
                        .record("odt.export.inline_content_control", ModelOutcome::Degraded);
                    self.write_inlines(&sdt.inlines, depth + 1)?;
                }
                InlineNode::Drawing(drawing) => {
                    if let Some(part_name) = self.available_media.get(&drawing.media).cloned() {
                        self.write_draw_frame(
                            &part_name,
                            drawing.extent,
                            drawing.descr.as_deref(),
                        )?;
                    } else {
                        self.write_alt(drawing.descr.as_deref(), "odt.export.drawing")?;
                    }
                }
                InlineNode::AnchoredDrawing(drawing) => {
                    if let Some(part_name) = self.available_media.get(&drawing.media).cloned() {
                        self.write_anchored_draw_frame(&part_name, drawing)?;
                    } else {
                        self.write_alt(drawing.descr.as_deref(), "odt.export.anchored_drawing")?;
                    }
                }
                InlineNode::Math(math) => {
                    self.reporter
                        .record("odt.export.math", ModelOutcome::Degraded);
                    self.write_text(&math.text)?;
                }
                InlineNode::Symbol(symbol) => {
                    self.reporter
                        .record("odt.export.symbol_font", ModelOutcome::Degraded);
                    if let Some(character) = char::from_u32(symbol.char) {
                        self.write_text(&character.to_string())?;
                    }
                }
                InlineNode::NoBreakHyphen(_) => self.write_text("\u{2011}")?,
                InlineNode::SoftHyphen(_) => self.write_text("\u{00ad}")?,
                InlineNode::PositionalTab(_) => {
                    self.reporter
                        .record("odt.export.positional_tab", ModelOutcome::Degraded);
                    self.push("<text:tab/>")?;
                }
                InlineNode::EmbeddedObject(_) => self
                    .reporter
                    .record("odt.export.embedded_object", ModelOutcome::Omitted),
                InlineNode::TextBox(text_box) => self.write_text_box(text_box, depth + 1)?,
                InlineNode::Group(group) => {
                    if self.drawing_namespaces_available
                        && let Some((shape, element)) = single_box_shape(group)
                    {
                        self.write_group_box_shape(group, shape, element)?;
                    } else if self.drawing_namespaces_available
                        && let Some(shape) = single_line_shape(group)
                    {
                        self.write_group_line(group, shape)?;
                    } else if self.drawing_namespaces_available
                        && top_group_emittable(group, &self.available_media)
                    {
                        self.write_group_container(group)?;
                    } else {
                        self.reporter
                            .record("odt.export.group", ModelOutcome::Omitted);
                    }
                }
                InlineNode::NoteReference(note) => {
                    if self.master_page {
                        self.reporter
                            .record("odt.export.header_footer.note", ModelOutcome::Omitted);
                    } else {
                        self.write_note(note, depth + 1)?;
                    }
                }
                InlineNode::CommentReference(reference) => {
                    self.write_comment(reference, depth + 1)?
                }
                InlineNode::CommentRangeStart(_) | InlineNode::CommentRangeEnd(_) => self
                    .reporter
                    .record("odt.export.comment_range", ModelOutcome::Omitted),
                InlineNode::BookmarkStart(start) => {
                    self.write_bookmark_marker("bookmark-start", start.bookmark)?
                }
                InlineNode::BookmarkEnd(end) => {
                    self.write_bookmark_marker("bookmark-end", end.bookmark)?
                }
                InlineNode::MoveRangeStart(_) | InlineNode::MoveRangeEnd(_) => self
                    .reporter
                    .record("odt.export.move_range", ModelOutcome::Omitted),
                InlineNode::FieldRangeStart(_) | InlineNode::FieldRangeEnd(_) => self
                    .reporter
                    .record("odt.export.field_range", ModelOutcome::Degraded),
                InlineNode::HorizontalRule(_) => self
                    .reporter
                    .record("odt.export.horizontal_rule", ModelOutcome::Omitted),
                InlineNode::NoteNumberMark(_) => self
                    .reporter
                    .record("odt.export.note_number_mark", ModelOutcome::Omitted),
            }
        }
        Ok(())
    }

    fn write_note(&mut self, reference: &NoteReference, depth: usize) -> Result<(), OdfError> {
        self.check_depth(depth)?;
        if self.note_depth != 0 {
            self.reporter
                .record("odt.export.nested_note", ModelOutcome::Omitted);
            return Ok(());
        }
        self.notes = checked_add(self.notes, 1, "odt_export_notes", self.limits.max_notes)?;
        let definition = match reference.kind {
            NoteKind::Footnote => self.footnotes.get(&reference.note),
            NoteKind::Endnote => self.endnotes.get(&reference.note),
        }
        .cloned()
        .ok_or(OdfError::InvalidModel)?;
        let occurrence = match reference.kind {
            NoteKind::Footnote => self.footnote_occurrences.entry(reference.note).or_default(),
            NoteKind::Endnote => self.endnote_occurrences.entry(reference.note).or_default(),
        };
        let occurrence_index = *occurrence;
        *occurrence = occurrence.checked_add(1).ok_or(OdfError::InvalidModel)?;
        match reference.kind {
            NoteKind::Footnote => {
                self.emitted_footnotes.insert(reference.note);
            }
            NoteKind::Endnote => {
                self.emitted_endnotes.insert(reference.note);
            }
        }
        if occurrence_index != 0 {
            self.reporter
                .record("odt.export.shared_note_reference", ModelOutcome::Degraded);
        }

        self.push("<text:note text:id=\"note-")?;
        self.push(&reference.note.node_id().to_string())?;
        if occurrence_index != 0 {
            self.push("-")?;
            self.push(&(occurrence_index + 1).to_string())?;
        }
        self.push("\" text:note-class=\"")?;
        self.push(match reference.kind {
            NoteKind::Footnote => "footnote",
            NoteKind::Endnote => "endnote",
        })?;
        self.push("\"><text:note-citation/><text:note-body>")?;
        self.note_depth += 1;
        let result = self.write_blocks(&definition.blocks, depth + 1);
        self.note_depth -= 1;
        result?;
        self.push("</text:note-body></text:note>")
    }

    fn write_comment(
        &mut self,
        reference: &CommentReference,
        depth: usize,
    ) -> Result<(), OdfError> {
        self.check_depth(depth)?;
        let definition = self
            .comments
            .get(&reference.comment)
            .cloned()
            .ok_or(OdfError::InvalidModel)?;
        self.push("<office:annotation xmlns:dc=\"http://purl.org/dc/elements/1.1/\">")?;
        if let Some(author) = &definition.author {
            if is_representable(author) {
                self.push("<dc:creator>")?;
                self.write_pcdata(author)?;
                self.push("</dc:creator>")?;
            } else {
                self.reporter
                    .record("odt.export.comment_author", ModelOutcome::Omitted);
            }
        }
        if let Some(date) = &definition.date {
            if is_representable(date) {
                self.push("<dc:date>")?;
                self.write_pcdata(date)?;
                self.push("</dc:date>")?;
            } else {
                self.reporter
                    .record("odt.export.comment_date", ModelOutcome::Omitted);
            }
        }
        self.write_blocks(&definition.blocks, depth + 1)?;
        self.push("</office:annotation>")
    }

    fn write_toc(&mut self, sdt: &BlockSdt, depth: usize) -> Result<(), OdfError> {
        self.check_depth(depth)?;
        let mut name = match &sdt.properties.tag {
            Some(tag) if is_representable(tag) => tag.clone(),
            _ => {
                self.toc_count += 1;
                format!("Table of Contents{}", self.toc_count)
            }
        };
        while self.emitted_toc_names.contains(&name) {
            self.toc_count += 1;
            name = format!("Table of Contents{}", self.toc_count);
        }
        self.emitted_toc_names.insert(name.clone());
        self.push("<text:table-of-content text:name=\"")?;
        push_escaped_attribute(&mut self.xml, &name, self.limits.max_content_bytes)?;
        self.push("\"><text:table-of-content-source text:outline-level=\"10\"/><text:index-body>")?;
        self.write_blocks(&sdt.blocks, depth + 1)?;
        self.push("</text:index-body></text:table-of-content>")
    }

    fn write_text_box(&mut self, text_box: &TextBox, depth: usize) -> Result<(), OdfError> {
        self.check_depth(depth)?;
        if text_box.anchor.is_some() || text_box.fill.is_some() || text_box.border.is_some() {
            self.reporter
                .record("odt.export.text_box_properties", ModelOutcome::Degraded);
        }
        if let Some(extent) = &text_box.extent {
            self.push(
                "<draw:frame xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" svg:width=\"",
            )?;
            self.push(&emu_to_cm(extent.width_emu))?;
            self.push("\" svg:height=\"")?;
            self.push(&emu_to_cm(extent.height_emu))?;
            self.push("\"><draw:text-box>")?;
        } else {
            self.push(
                "<draw:frame xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\"><draw:text-box>",
            )?;
        }
        self.write_blocks(&text_box.blocks, depth + 1)?;
        self.push("</draw:text-box></draw:frame>")
    }

    fn report_unreferenced_notes(&mut self) {
        for id in self.footnotes.keys() {
            if !self.emitted_footnotes.contains(id) {
                self.reporter
                    .record("odt.export.unreferenced_note", ModelOutcome::Omitted);
            }
        }
        for id in self.endnotes.keys() {
            if !self.emitted_endnotes.contains(id) {
                self.reporter
                    .record("odt.export.unreferenced_note", ModelOutcome::Omitted);
            }
        }
    }

    fn write_bookmark_marker(
        &mut self,
        element: &str,
        bookmark: BookmarkId,
    ) -> Result<(), OdfError> {
        let Some(name) = self.bookmarks.get(&bookmark).cloned() else {
            self.reporter
                .record("odt.export.bookmark", ModelOutcome::Omitted);
            return Ok(());
        };
        if !is_representable(&name) {
            self.reporter
                .record("odt.export.bookmark", ModelOutcome::Omitted);
            return Ok(());
        }
        let max = self.limits.max_content_bytes;
        self.push("<text:")?;
        self.push(element)?;
        self.push(" text:name=\"")?;
        push_escaped_attribute(&mut self.xml, &name, max)?;
        self.push("\"/>")?;
        Ok(())
    }

    fn write_draw_frame(
        &mut self,
        part_name: &str,
        extent: Option<Extent>,
        descr: Option<&str>,
    ) -> Result<(), OdfError> {
        let max = self.limits.max_content_bytes;
        self.push("<draw:frame")?;
        if let Some(extent) = extent {
            self.push(" svg:width=\"")?;
            self.push(&emu_to_cm(extent.width_emu))?;
            self.push("\" svg:height=\"")?;
            self.push(&emu_to_cm(extent.height_emu))?;
            self.push("\"")?;
        }
        self.push("><draw:image xlink:href=\"")?;
        push_escaped_attribute(&mut self.xml, part_name, max)?;
        self.push("\"/>")?;
        self.write_frame_title(descr)?;
        self.push("</draw:frame>")
    }

    fn write_anchored_draw_frame(
        &mut self,
        part_name: &str,
        drawing: &AnchoredDrawing,
    ) -> Result<(), OdfError> {
        let max = self.limits.max_content_bytes;
        let anchor = &drawing.anchor;
        let mut graphic = self.build_graphic_style(anchor);
        if anchor.wrap_polygon.is_some() {
            self.reporter
                .record("odt.export.anchor_wrap_polygon", ModelOutcome::Degraded);
        }
        graphic.mirror_h = drawing.flip_h;
        graphic.mirror_v = drawing.flip_v;
        let border_emittable = drawing.border.as_ref().filter(|border| {
            border.dash.is_none()
                && border.head_end.is_none()
                && border.tail_end.is_none()
                && border.color.a == 255
        });
        if let Some(border) = border_emittable {
            graphic.border = Some((
                (border.color.r, border.color.g, border.color.b),
                emu_snapped_to_cm(border.width_emu),
            ));
        }
        if drawing.crop.is_some()
            || drawing.rotation.is_some()
            || (drawing.border.is_some() && border_emittable.is_none())
        {
            self.reporter.record(
                "odt.export.anchor_picture_transform",
                ModelOutcome::Degraded,
            );
        }
        let anchor_type = self.anchor_type_name(
            anchor.horizontal.relative_from,
            anchor.vertical.relative_from,
        );
        graphic.horizontal_rel = horizontal_rel_name(anchor_type, anchor.horizontal.relative_from);
        graphic.vertical_rel = vertical_rel_name(anchor_type, anchor.vertical.relative_from);
        let graphic_name = (!graphic.is_empty()).then(|| {
            let name = graphic.name();
            self.styles().graphic.insert(graphic);
            name
        });
        let x_emu = self.anchor_axis_svg(anchor.horizontal.position);
        let y_emu = self.anchor_axis_svg_v(anchor.vertical.position);
        self.push("<draw:frame text:anchor-type=\"")?;
        self.push(anchor_type)?;
        self.push("\"")?;
        if let Some(name) = &graphic_name {
            self.push(" draw:style-name=\"")?;
            self.push(name)?;
            self.push("\"")?;
        }
        if let Some(z_index) = drawing.relative_height {
            self.push(" draw:z-index=\"")?;
            self.push(&z_index.to_string())?;
            self.push("\"")?;
        }
        self.push(" svg:x=\"")?;
        self.push(&emu_to_cm(x_emu))?;
        self.push("\" svg:y=\"")?;
        self.push(&emu_to_cm(y_emu))?;
        self.push("\" svg:width=\"")?;
        self.push(&emu_to_cm(drawing.extent.width_emu))?;
        self.push("\" svg:height=\"")?;
        self.push(&emu_to_cm(drawing.extent.height_emu))?;
        self.push("\"><draw:image xlink:href=\"")?;
        push_escaped_attribute(&mut self.xml, part_name, max)?;
        self.push("\"/>")?;
        self.write_frame_title(drawing.descr.as_deref())?;
        self.push("</draw:frame>")
    }

    fn build_graphic_style(&mut self, anchor: &DrawingAnchor) -> OdtGraphicStyle {
        let (wrap, run_through) = match anchor.wrap {
            WrapMode::Square => (None, None),
            WrapMode::TopAndBottom => (Some("none"), None),
            WrapMode::None => (
                Some("run-through"),
                Some(if anchor.behind_doc {
                    "background"
                } else {
                    "foreground"
                }),
            ),
            WrapMode::Tight | WrapMode::Through => {
                self.reporter
                    .record("odt.export.anchor_wrap_contour", ModelOutcome::Degraded);
                (None, None)
            }
        };
        if anchor.behind_doc && anchor.wrap != WrapMode::None {
            self.reporter
                .record("odt.export.anchor_behind_doc", ModelOutcome::Degraded);
        }
        if matches!(
            anchor.vertical.position,
            VerticalPosition::Align(VerticalAlign::Inside | VerticalAlign::Outside)
        ) {
            self.reporter
                .record("odt.export.anchor_vertical_align", ModelOutcome::Degraded);
        }
        let distances = &anchor.wrap_distances;
        OdtGraphicStyle {
            wrap,
            run_through,
            margin_top: (distances.top_emu != 0).then_some(distances.top_emu),
            margin_bottom: (distances.bottom_emu != 0).then_some(distances.bottom_emu),
            margin_left: (distances.start_emu != 0).then_some(distances.start_emu),
            margin_right: (distances.end_emu != 0).then_some(distances.end_emu),
            fill: None,
            fill_gradient: None,
            fill_none: false,
            stroke: None,
            stroke_dash: None,
            stroke_none: false,
            horizontal_pos: horizontal_pos_name(anchor.horizontal.position),
            vertical_pos: vertical_pos_name(anchor.vertical.position),
            horizontal_rel: None,
            vertical_rel: None,
            mirror_h: false,
            mirror_v: false,
            border: None,
        }
    }

    fn anchor_type_name(
        &mut self,
        horizontal: HorizontalAnchor,
        vertical: VerticalAnchor,
    ) -> &'static str {
        match (horizontal, vertical) {
            (HorizontalAnchor::Page, VerticalAnchor::Page) => "page",
            (HorizontalAnchor::Column, VerticalAnchor::Paragraph) => "paragraph",
            _ => {
                self.reporter
                    .record("odt.export.anchor_rel", ModelOutcome::Degraded);
                if matches!(horizontal, HorizontalAnchor::Page)
                    || matches!(vertical, VerticalAnchor::Page)
                {
                    "page"
                } else {
                    "paragraph"
                }
            }
        }
    }

    fn anchor_offset_emu(&mut self, offset: Option<i64>) -> i64 {
        match offset {
            Some(value) if value >= 0 => value,
            Some(_) => {
                self.reporter
                    .record("odt.export.anchor_offset_negative", ModelOutcome::Degraded);
                0
            }
            None => {
                self.reporter
                    .record("odt.export.anchor_align", ModelOutcome::Degraded);
                0
            }
        }
    }

    fn anchor_axis_svg(&mut self, position: HorizontalPosition) -> i64 {
        match horizontal_position_offset(position) {
            Some(value) if value >= 0 => value,
            Some(_) => {
                self.reporter
                    .record("odt.export.anchor_offset_negative", ModelOutcome::Degraded);
                0
            }
            None => 0,
        }
    }

    fn anchor_axis_svg_v(&mut self, position: VerticalPosition) -> i64 {
        match vertical_position_offset(position) {
            Some(value) if value >= 0 => value,
            Some(_) => {
                self.reporter
                    .record("odt.export.anchor_offset_negative", ModelOutcome::Degraded);
                0
            }
            None => 0,
        }
    }

    fn apply_shape_fill_stroke(
        &mut self,
        graphic: &mut OdtGraphicStyle,
        shape: &GroupShape,
        allow_fill: bool,
    ) {
        if allow_fill {
            match shape.fill {
                Some(Fill::Solid(color)) => {
                    if color.a != 255 {
                        self.reporter
                            .record("odt.export.shape_fill_opacity", ModelOutcome::Degraded);
                    }
                    graphic.fill = Some((color.r, color.g, color.b));
                }
                Some(Fill::Gradient { ref stops, kind }) => match (stops.first(), stops.last()) {
                    (Some(first), Some(last)) => {
                        if stops.len() != 2 || first.position != 0 || last.position != 100_000 {
                            self.reporter.record(
                                "odt.export.shape_fill_gradient_stops",
                                ModelOutcome::Degraded,
                            );
                        }
                        if first.color.a != 255 || last.color.a != 255 {
                            self.reporter
                                .record("odt.export.shape_fill_opacity", ModelOutcome::Degraded);
                        }
                        let (style, angle_tenths) = match kind {
                            GradientKind::Linear { angle } => {
                                let tenths = if angle.rem_euclid(6000) == 0 {
                                    angle / 6000
                                } else {
                                    self.reporter.record(
                                        "odt.export.shape_fill_gradient_angle",
                                        ModelOutcome::Degraded,
                                    );
                                    (f64::from(angle) / 6000.0).round() as i32
                                };
                                ("linear", tenths)
                            }
                            GradientKind::Radial => ("radial", 0),
                        };
                        let def = OdtGradientDef {
                            style,
                            start: (first.color.r, first.color.g, first.color.b),
                            end: (last.color.r, last.color.g, last.color.b),
                            angle_tenths,
                        };
                        self.gradient_defs.insert(def);
                        graphic.fill_gradient = Some(def);
                    }
                    _ => {
                        self.reporter
                            .record("odt.export.shape_fill_gradient", ModelOutcome::Degraded);
                        graphic.fill_none = true;
                    }
                },
                None => graphic.fill_none = true,
            }
        } else if shape.fill.is_some() {
            self.reporter
                .record("odt.export.line_fill", ModelOutcome::Degraded);
        }
        if let Some(stroke) = &shape.stroke {
            if stroke.head_end.is_some() || stroke.tail_end.is_some() {
                self.reporter
                    .record("odt.export.shape_stroke_detail", ModelOutcome::Degraded);
            }
            if stroke.color.a != 255 {
                self.reporter
                    .record("odt.export.shape_stroke_opacity", ModelOutcome::Degraded);
            }
            graphic.stroke_dash = stroke.dash.and_then(OdtDashDef::from_style);
            if let Some(dash) = graphic.stroke_dash {
                self.dash_defs.insert(dash);
            }
            graphic.stroke = Some((
                (stroke.color.r, stroke.color.g, stroke.color.b),
                stroke.width_emu,
            ));
        } else {
            graphic.stroke_none = true;
        }
    }

    fn register_graphic_style(&mut self, graphic: OdtGraphicStyle) -> Option<String> {
        (!graphic.is_empty()).then(|| {
            let name = graphic.name();
            self.styles().graphic.insert(graphic);
            name
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn push_box_shape_element(
        &mut self,
        element: &str,
        style_name: Option<&str>,
        anchor_type: Option<&str>,
        z_index: Option<u32>,
        x: i64,
        y: i64,
        width: i64,
        height: i64,
    ) -> Result<(), OdfError> {
        self.push("<")?;
        self.push(element)?;
        if let Some(anchor_type) = anchor_type {
            self.push(" text:anchor-type=\"")?;
            self.push(anchor_type)?;
            self.push("\"")?;
        }
        if let Some(name) = style_name {
            self.push(" draw:style-name=\"")?;
            self.push(name)?;
            self.push("\"")?;
        }
        if let Some(z_index) = z_index {
            self.push(" draw:z-index=\"")?;
            self.push(&z_index.to_string())?;
            self.push("\"")?;
        }
        self.push(" svg:x=\"")?;
        self.push(&emu_to_cm(x))?;
        self.push("\" svg:y=\"")?;
        self.push(&emu_to_cm(y))?;
        self.push("\" svg:width=\"")?;
        self.push(&emu_to_cm(width))?;
        self.push("\" svg:height=\"")?;
        self.push(&emu_to_cm(height))?;
        self.push("\"/>")
    }

    #[allow(clippy::too_many_arguments)]
    fn push_line_element(
        &mut self,
        style_name: Option<&str>,
        anchor_type: Option<&str>,
        z_index: Option<u32>,
        x1: i64,
        y1: i64,
        x2: i64,
        y2: i64,
    ) -> Result<(), OdfError> {
        self.push("<draw:line")?;
        if let Some(anchor_type) = anchor_type {
            self.push(" text:anchor-type=\"")?;
            self.push(anchor_type)?;
            self.push("\"")?;
        }
        if let Some(name) = style_name {
            self.push(" draw:style-name=\"")?;
            self.push(name)?;
            self.push("\"")?;
        }
        if let Some(z_index) = z_index {
            self.push(" draw:z-index=\"")?;
            self.push(&z_index.to_string())?;
            self.push("\"")?;
        }
        self.push(" svg:x1=\"")?;
        self.push(&emu_to_cm(x1))?;
        self.push("\" svg:y1=\"")?;
        self.push(&emu_to_cm(y1))?;
        self.push("\" svg:x2=\"")?;
        self.push(&emu_to_cm(x2))?;
        self.push("\" svg:y2=\"")?;
        self.push(&emu_to_cm(y2))?;
        self.push("\"/>")
    }

    fn write_group_box_shape(
        &mut self,
        group: &WordprocessingGroup,
        shape: &GroupShape,
        element: &'static str,
    ) -> Result<(), OdfError> {
        let Some(anchor) = &group.anchor else {
            self.reporter
                .record("odt.export.group", ModelOutcome::Omitted);
            return Ok(());
        };
        if shape.flip_h || shape.flip_v || shape.rotation.is_some() {
            self.reporter
                .record("odt.export.shape_transform", ModelOutcome::Degraded);
        }
        let mut graphic = self.build_graphic_style(anchor);
        self.apply_shape_fill_stroke(&mut graphic, shape, true);
        let graphic_name = self.register_graphic_style(graphic);
        let anchor_type = self.anchor_type_name(
            anchor.horizontal.relative_from,
            anchor.vertical.relative_from,
        );
        let x_emu = self.anchor_offset_emu(horizontal_position_offset(anchor.horizontal.position));
        let y_emu = self.anchor_offset_emu(vertical_position_offset(anchor.vertical.position));
        self.push_box_shape_element(
            element,
            graphic_name.as_deref(),
            Some(anchor_type),
            group.relative_height,
            x_emu,
            y_emu,
            group.extent.width_emu,
            group.extent.height_emu,
        )
    }

    fn write_group_line(
        &mut self,
        group: &WordprocessingGroup,
        shape: &GroupShape,
    ) -> Result<(), OdfError> {
        let Some(anchor) = &group.anchor else {
            self.reporter
                .record("odt.export.group", ModelOutcome::Omitted);
            return Ok(());
        };
        let mut graphic = self.build_graphic_style(anchor);
        self.apply_shape_fill_stroke(&mut graphic, shape, false);
        let graphic_name = self.register_graphic_style(graphic);
        let anchor_type = self.anchor_type_name(
            anchor.horizontal.relative_from,
            anchor.vertical.relative_from,
        );
        let origin_x =
            self.anchor_offset_emu(horizontal_position_offset(anchor.horizontal.position));
        let origin_y = self.anchor_offset_emu(vertical_position_offset(anchor.vertical.position));
        let (x1, y1, x2, y2) = line_endpoints(
            origin_x,
            origin_y,
            group.extent.width_emu,
            group.extent.height_emu,
            shape.flip_h,
            shape.flip_v,
        );
        self.push_line_element(
            graphic_name.as_deref(),
            Some(anchor_type),
            group.relative_height,
            x1,
            y1,
            x2,
            y2,
        )
    }

    fn write_group_container(&mut self, group: &WordprocessingGroup) -> Result<(), OdfError> {
        let Some(anchor) = &group.anchor else {
            self.reporter
                .record("odt.export.group", ModelOutcome::Omitted);
            return Ok(());
        };
        if anchor.wrap != WrapMode::Square || !anchor.wrap_distances.is_zero() || anchor.behind_doc
        {
            self.reporter
                .record("odt.export.group_wrap", ModelOutcome::Degraded);
        }
        let anchor_type = self.anchor_type_name(
            anchor.horizontal.relative_from,
            anchor.vertical.relative_from,
        );
        let base_x = self.anchor_offset_emu(horizontal_position_offset(anchor.horizontal.position));
        let base_y = self.anchor_offset_emu(vertical_position_offset(anchor.vertical.position));
        self.push("<draw:g text:anchor-type=\"")?;
        self.push(anchor_type)?;
        self.push("\"")?;
        if let Some(z_index) = group.relative_height {
            self.push(" draw:z-index=\"")?;
            self.push(&z_index.to_string())?;
            self.push("\"")?;
        }
        self.push(">")?;
        self.write_group_children(&group.children, base_x, base_y)?;
        self.push("</draw:g>")
    }

    fn write_group_children(
        &mut self,
        children: &[GroupChild],
        base_x: i64,
        base_y: i64,
    ) -> Result<(), OdfError> {
        for child in children {
            if !group_child_emittable(child, &self.available_media) {
                self.reporter
                    .record("odt.export.group_child", ModelOutcome::Omitted);
                continue;
            }
            match child {
                GroupChild::Shape(shape) => {
                    let abs_x = base_x + shape.offset.x_emu;
                    let abs_y = base_y + shape.offset.y_emu;
                    if shape.geometry == ShapeGeometry::Line {
                        let mut graphic = OdtGraphicStyle::default();
                        self.apply_shape_fill_stroke(&mut graphic, shape, false);
                        let name = self.register_graphic_style(graphic);
                        let (x1, y1, x2, y2) = line_endpoints(
                            abs_x,
                            abs_y,
                            shape.extent.width_emu,
                            shape.extent.height_emu,
                            shape.flip_h,
                            shape.flip_v,
                        );
                        self.push_line_element(name.as_deref(), None, None, x1, y1, x2, y2)?;
                    } else if let Some(element) = box_shape_element(shape.geometry) {
                        let mut graphic = OdtGraphicStyle::default();
                        self.apply_shape_fill_stroke(&mut graphic, shape, true);
                        let name = self.register_graphic_style(graphic);
                        self.push_box_shape_element(
                            element,
                            name.as_deref(),
                            None,
                            None,
                            abs_x,
                            abs_y,
                            shape.extent.width_emu,
                            shape.extent.height_emu,
                        )?;
                    }
                }
                GroupChild::Picture(picture) => {
                    let abs_x = base_x + picture.offset.x_emu;
                    let abs_y = base_y + picture.offset.y_emu;
                    if let Some(part_name) = self.available_media.get(&picture.media).cloned() {
                        self.write_group_picture(&part_name, abs_x, abs_y, picture)?;
                    }
                }
                GroupChild::Group(nested) => {
                    let nested_base_x = base_x + nested.transform.offset.x_emu;
                    let nested_base_y = base_y + nested.transform.offset.y_emu;
                    self.push("<draw:g>")?;
                    self.write_group_children(&nested.children, nested_base_x, nested_base_y)?;
                    self.push("</draw:g>")?;
                }
                _ => continue,
            }
        }
        Ok(())
    }

    fn write_group_picture(
        &mut self,
        part_name: &str,
        abs_x: i64,
        abs_y: i64,
        picture: &GroupPicture,
    ) -> Result<(), OdfError> {
        let max = self.limits.max_content_bytes;
        self.push("<draw:frame svg:x=\"")?;
        self.push(&emu_to_cm(abs_x))?;
        self.push("\" svg:y=\"")?;
        self.push(&emu_to_cm(abs_y))?;
        self.push("\" svg:width=\"")?;
        self.push(&emu_to_cm(picture.extent.width_emu))?;
        self.push("\" svg:height=\"")?;
        self.push(&emu_to_cm(picture.extent.height_emu))?;
        self.push("\"><draw:image xlink:href=\"")?;
        push_escaped_attribute(&mut self.xml, part_name, max)?;
        self.push("\"/>")?;
        self.write_frame_title(picture.descr.as_deref())?;
        self.push("</draw:frame>")
    }

    fn write_frame_title(&mut self, descr: Option<&str>) -> Result<(), OdfError> {
        let Some(descr) = descr else {
            return Ok(());
        };
        let sanitized: String = descr
            .chars()
            .filter_map(|character| {
                if matches!(character, '\t' | '\n' | '\r') {
                    Some(' ')
                } else if is_xml_character(character) {
                    Some(character)
                } else {
                    None
                }
            })
            .collect();
        let trimmed = sanitized.trim();
        if !trimmed.is_empty() {
            self.push("<svg:title>")?;
            self.push(&quick_xml::escape::escape(trimmed))?;
            self.push("</svg:title>")?;
        }
        Ok(())
    }

    fn write_alt(
        &mut self,
        description: Option<&str>,
        feature: &'static str,
    ) -> Result<(), OdfError> {
        if let Some(description) = description {
            self.reporter.record(feature, ModelOutcome::Degraded);
            self.write_text(description)
        } else {
            self.reporter.record(feature, ModelOutcome::Omitted);
            Ok(())
        }
    }

    fn write_text(&mut self, text: &str) -> Result<(), OdfError> {
        self.text_bytes = checked_add(
            self.text_bytes,
            text.len(),
            "odt_export_text_bytes",
            self.limits.max_text_bytes,
        )?;
        let mut plain = String::new();
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            match character {
                ' ' => {
                    self.flush_plain(&mut plain)?;
                    let mut count = 1_usize;
                    while characters.peek() == Some(&' ') {
                        characters.next();
                        count += 1;
                    }
                    if count == 1 {
                        self.push("<text:s/>")?;
                    } else {
                        self.push("<text:s text:c=\"")?;
                        self.push(&count.to_string())?;
                        self.push("\"/>")?;
                    }
                }
                '\t' => {
                    self.flush_plain(&mut plain)?;
                    self.push("<text:tab/>")?;
                }
                '\r' => {
                    self.flush_plain(&mut plain)?;
                    if characters.peek() == Some(&'\n') {
                        characters.next();
                    }
                    self.push("<text:line-break/>")?;
                }
                '\n' => {
                    self.flush_plain(&mut plain)?;
                    self.push("<text:line-break/>")?;
                }
                value if is_xml_character(value) => plain.push(value),
                _ => return Err(OdfError::InvalidXmlCharacter),
            }
        }
        self.flush_plain(&mut plain)
    }

    fn flush_plain(&mut self, plain: &mut String) -> Result<(), OdfError> {
        if plain.is_empty() {
            return Ok(());
        }
        let escaped = quick_xml::escape::escape(plain.as_str()).into_owned();
        plain.clear();
        self.push(&escaped)
    }

    fn write_pcdata(&mut self, text: &str) -> Result<(), OdfError> {
        self.text_bytes = checked_add(
            self.text_bytes,
            text.len(),
            "odt_export_text_bytes",
            self.limits.max_text_bytes,
        )?;
        let escaped = quick_xml::escape::escape(text).into_owned();
        self.push(&escaped)
    }
}

fn table_row_width(row: &TableRow) -> Result<usize, OdfError> {
    row.cells.iter().try_fold(0_usize, |width, cell| {
        width
            .checked_add(cell.properties.grid_span.unwrap_or(1) as usize)
            .ok_or(OdfError::SerializationFailed)
    })
}

fn analyze_table_merges(table: &Table) -> Result<TableMergeAnalysis, OdfError> {
    let mut analysis = TableMergeAnalysis::default();
    let mut active = BTreeMap::<usize, ActiveVerticalMerge>::new();
    for (row_index, row) in table.rows.iter().enumerate() {
        let mut previous = std::mem::take(&mut active);
        let mut column = 0_usize;
        for (cell_index, cell) in row.cells.iter().enumerate() {
            let span = cell.properties.grid_span.unwrap_or(1);
            let coordinate = (row_index, cell_index);
            match cell.properties.vertical_merge {
                Some(VerticalMerge::Restart) => {
                    analysis.row_spans.insert(coordinate, 1);
                    active.insert(
                        column,
                        ActiveVerticalMerge {
                            anchor: coordinate,
                            span,
                        },
                    );
                }
                Some(VerticalMerge::Continue) if canonical_continuation_cell(cell) => {
                    if let Some(previous_merge) = previous.remove(&column)
                        && previous_merge.span == span
                    {
                        let row_span = analysis
                            .row_spans
                            .get_mut(&previous_merge.anchor)
                            .ok_or(OdfError::SerializationFailed)?;
                        *row_span = row_span
                            .checked_add(1)
                            .ok_or(OdfError::SerializationFailed)?;
                        analysis.continuations.insert(coordinate);
                        active.insert(column, previous_merge);
                    }
                }
                Some(VerticalMerge::Continue) | None => {}
            }
            column = column
                .checked_add(span as usize)
                .ok_or(OdfError::SerializationFailed)?;
        }
    }
    Ok(analysis)
}

fn canonical_continuation_cell(cell: &TableCell) -> bool {
    let mut properties = cell.properties.clone();
    properties.grid_span = None;
    properties.vertical_merge = None;
    properties == TableCellProperties::default()
        && matches!(
            cell.blocks.as_slice(),
            [BlockNode::Paragraph(paragraph)]
                if paragraph.properties == ParagraphProperties::default()
                    && paragraph.inlines.is_empty()
        )
}

fn odt_list_label(
    level: u8,
    format: Option<&NumberFormat>,
    template: Option<&str>,
) -> Option<OdtListLabel> {
    match format {
        Some(NumberFormat::Bullet) => {
            let glyph = template.unwrap_or("•");
            let mut characters = glyph.chars();
            let character = characters.next()?;
            if characters.next().is_some() || !is_xml_character(character) {
                return None;
            }
            Some(OdtListLabel::Bullet(glyph.to_owned()))
        }
        Some(format) => {
            let format = match format {
                NumberFormat::Decimal => "1",
                NumberFormat::LowerLetter => "a",
                NumberFormat::UpperLetter => "A",
                NumberFormat::LowerRoman => "i",
                NumberFormat::UpperRoman => "I",
                _ => return None,
            };
            let placeholder = format!("%{}", u16::from(level) + 1);
            let template = template
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{placeholder}."));
            let (prefix, suffix) = template.split_once(&placeholder)?;
            if prefix.contains('%')
                || suffix.contains('%')
                || !prefix.chars().all(is_xml_character)
                || !suffix.chars().all(is_xml_character)
            {
                return None;
            }
            Some(OdtListLabel::Number {
                format,
                prefix: prefix.to_owned(),
                suffix: suffix.to_owned(),
            })
        }
        None => None,
    }
}

fn odt_list_style_name(levels: &BTreeMap<u8, OdtListLevel>) -> String {
    let mut hash = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128;
    for level in levels.values() {
        hash_bytes_128(&mut hash, &[level.level]);
        hash_bytes_128(&mut hash, &level.start.to_le_bytes());
        match &level.label {
            OdtListLabel::Bullet(glyph) => {
                hash_bytes_128(&mut hash, b"bullet");
                hash_bytes_128(&mut hash, glyph.as_bytes());
            }
            OdtListLabel::Number {
                format,
                prefix,
                suffix,
            } => {
                hash_bytes_128(&mut hash, b"number");
                hash_bytes_128(&mut hash, format.as_bytes());
                hash_bytes_128(&mut hash, prefix.as_bytes());
                hash_bytes_128(&mut hash, suffix.as_bytes());
            }
        }
    }
    format!("L_{hash:032x}")
}

fn hash_bytes_128(hash: &mut u128, bytes: &[u8]) {
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    for byte in bytes {
        *hash ^= u128::from(*byte);
        *hash = hash.wrapping_mul(PRIME);
    }
    *hash ^= 0xff;
    *hash = hash.wrapping_mul(PRIME);
}

#[allow(clippy::too_many_arguments)]
fn automatic_styles_xml(
    styles: &AutomaticStyles,
    list_styles: &BTreeMap<NumberingInstanceId, OdtListStyle>,
    max_content_bytes: usize,
) -> Result<String, OdfError> {
    let body = automatic_styles_body(styles, list_styles, max_content_bytes)?;
    if body.is_empty() {
        return Ok(String::new());
    }
    let mut xml = String::new();
    push_bounded(&mut xml, "<office:automatic-styles>", max_content_bytes)?;
    push_bounded(&mut xml, &body, max_content_bytes)?;
    push_bounded(&mut xml, "</office:automatic-styles>", max_content_bytes)?;
    Ok(xml)
}

fn automatic_styles_body(
    styles: &AutomaticStyles,
    list_styles: &BTreeMap<NumberingInstanceId, OdtListStyle>,
    max_content_bytes: usize,
) -> Result<String, OdfError> {
    let paragraph_styles = &styles.paragraph;
    let run_styles = &styles.run;
    let column_styles = &styles.column;
    let cell_styles = &styles.cell;
    let row_styles = &styles.row;
    let table_styles = &styles.table;
    let graphic_styles = &styles.graphic;
    if paragraph_styles.is_empty()
        && run_styles.is_empty()
        && list_styles.is_empty()
        && column_styles.is_empty()
        && cell_styles.is_empty()
        && row_styles.is_empty()
        && table_styles.is_empty()
        && graphic_styles.is_empty()
    {
        return Ok(String::new());
    }
    let mut xml = String::new();
    for &width in column_styles {
        push_bounded(&mut xml, "<style:style style:name=\"", max_content_bytes)?;
        push_bounded(&mut xml, &column_style_name(width), max_content_bytes)?;
        push_bounded(
            &mut xml,
            "\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"",
            max_content_bytes,
        )?;
        push_bounded(&mut xml, &twips_to_pt(width), max_content_bytes)?;
        push_bounded(&mut xml, "\"/></style:style>", max_content_bytes)?;
    }
    for style in cell_styles {
        push_bounded(&mut xml, "<style:style style:name=\"", max_content_bytes)?;
        push_bounded(&mut xml, &style.name(), max_content_bytes)?;
        push_bounded(
            &mut xml,
            "\" style:family=\"table-cell\"><style:table-cell-properties",
            max_content_bytes,
        )?;
        push_cell_properties(&mut xml, style, max_content_bytes)?;
        push_bounded(&mut xml, "/></style:style>", max_content_bytes)?;
    }
    for style in row_styles {
        push_bounded(&mut xml, "<style:style style:name=\"", max_content_bytes)?;
        push_bounded(&mut xml, &style.name(), max_content_bytes)?;
        push_bounded(
            &mut xml,
            "\" style:family=\"table-row\"><style:table-row-properties",
            max_content_bytes,
        )?;
        push_row_properties(&mut xml, style, max_content_bytes)?;
        push_bounded(&mut xml, "/></style:style>", max_content_bytes)?;
    }
    for style in table_styles {
        push_bounded(&mut xml, "<style:style style:name=\"", max_content_bytes)?;
        push_bounded(&mut xml, &style.name(), max_content_bytes)?;
        push_bounded(
            &mut xml,
            "\" style:family=\"table\"><style:table-properties",
            max_content_bytes,
        )?;
        push_table_properties(&mut xml, style, max_content_bytes)?;
        push_bounded(&mut xml, "/></style:style>", max_content_bytes)?;
    }
    for style in paragraph_styles {
        push_bounded(&mut xml, "<style:style style:name=\"", max_content_bytes)?;
        push_bounded(&mut xml, &style.name(), max_content_bytes)?;
        push_bounded(
            &mut xml,
            "\" style:family=\"paragraph\"><style:paragraph-properties",
            max_content_bytes,
        )?;
        push_paragraph_properties(&mut xml, style, max_content_bytes)?;
        push_bounded(&mut xml, "/></style:style>", max_content_bytes)?;
    }
    for style in run_styles {
        push_bounded(&mut xml, "<style:style style:name=\"", max_content_bytes)?;
        push_bounded(&mut xml, &style.name(), max_content_bytes)?;
        push_bounded(
            &mut xml,
            "\" style:family=\"text\"><style:text-properties",
            max_content_bytes,
        )?;
        push_run_text_properties(&mut xml, style, max_content_bytes)?;
        push_bounded(&mut xml, "/></style:style>", max_content_bytes)?;
    }
    for style in graphic_styles {
        push_bounded(&mut xml, "<style:style style:name=\"", max_content_bytes)?;
        push_bounded(&mut xml, &style.name(), max_content_bytes)?;
        push_bounded(
            &mut xml,
            "\" style:family=\"graphic\"><style:graphic-properties",
            max_content_bytes,
        )?;
        push_graphic_properties(&mut xml, style, max_content_bytes)?;
        push_bounded(&mut xml, "/></style:style>", max_content_bytes)?;
    }
    let mut unique_list_styles = BTreeMap::<&str, &OdtListStyle>::new();
    for style in list_styles.values() {
        if let Some(previous) = unique_list_styles.insert(&style.name, style)
            && previous.levels != style.levels
        {
            return Err(OdfError::SerializationFailed);
        }
    }
    for style in unique_list_styles.into_values() {
        push_bounded(
            &mut xml,
            "<text:list-style style:name=\"",
            max_content_bytes,
        )?;
        push_bounded(&mut xml, &style.name, max_content_bytes)?;
        push_bounded(&mut xml, "\">", max_content_bytes)?;
        for level in style.levels.values() {
            match &level.label {
                OdtListLabel::Bullet(glyph) => {
                    push_bounded(
                        &mut xml,
                        "<text:list-level-style-bullet text:level=\"",
                        max_content_bytes,
                    )?;
                    push_bounded(
                        &mut xml,
                        &(u16::from(level.level) + 1).to_string(),
                        max_content_bytes,
                    )?;
                    push_bounded(&mut xml, "\" text:bullet-char=\"", max_content_bytes)?;
                    push_escaped_attribute(&mut xml, glyph, max_content_bytes)?;
                    push_bounded(&mut xml, "\"/>", max_content_bytes)?;
                }
                OdtListLabel::Number {
                    format,
                    prefix,
                    suffix,
                } => {
                    push_bounded(
                        &mut xml,
                        "<text:list-level-style-number text:level=\"",
                        max_content_bytes,
                    )?;
                    push_bounded(
                        &mut xml,
                        &(u16::from(level.level) + 1).to_string(),
                        max_content_bytes,
                    )?;
                    push_bounded(&mut xml, "\" style:num-format=\"", max_content_bytes)?;
                    push_bounded(&mut xml, format, max_content_bytes)?;
                    push_bounded(&mut xml, "\" style:num-prefix=\"", max_content_bytes)?;
                    push_escaped_attribute(&mut xml, prefix, max_content_bytes)?;
                    push_bounded(&mut xml, "\" style:num-suffix=\"", max_content_bytes)?;
                    push_escaped_attribute(&mut xml, suffix, max_content_bytes)?;
                    if level.start != 1 {
                        push_bounded(&mut xml, "\" text:start-value=\"", max_content_bytes)?;
                        push_bounded(&mut xml, &level.start.to_string(), max_content_bytes)?;
                    }
                    push_bounded(&mut xml, "\"/>", max_content_bytes)?;
                }
            }
        }
        push_bounded(&mut xml, "</text:list-style>", max_content_bytes)?;
    }
    Ok(xml)
}

fn used_list_styles(
    registry: &BTreeMap<NumberingInstanceId, OdtListStyle>,
    used: &BTreeSet<NumberingInstanceId>,
) -> BTreeMap<NumberingInstanceId, OdtListStyle> {
    used.iter()
        .filter_map(|id| registry.get(id).map(|style| (*id, style.clone())))
        .collect()
}

fn push_run_text_properties(
    xml: &mut String,
    style: &OdtRunStyle,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    if let Some(bold) = style.bold {
        push_bounded(
            xml,
            if bold {
                " fo:font-weight=\"bold\""
            } else {
                " fo:font-weight=\"normal\""
            },
            max_content_bytes,
        )?;
    }
    if let Some(italic) = style.italic {
        push_bounded(
            xml,
            if italic {
                " fo:font-style=\"italic\""
            } else {
                " fo:font-style=\"normal\""
            },
            max_content_bytes,
        )?;
    }
    if let Some(underline) = style.underline {
        push_bounded(
            xml,
            if underline {
                " style:text-underline-style=\"solid\""
            } else {
                " style:text-underline-style=\"none\""
            },
            max_content_bytes,
        )?;
    }
    if let Some(strike) = style.strike {
        push_bounded(
            xml,
            if strike {
                " style:text-line-through-style=\"solid\""
            } else {
                " style:text-line-through-style=\"none\""
            },
            max_content_bytes,
        )?;
    }
    if let Some((red, green, blue)) = style.color {
        push_bounded(xml, " fo:color=\"#", max_content_bytes)?;
        push_bounded(
            xml,
            &format!("{red:02x}{green:02x}{blue:02x}"),
            max_content_bytes,
        )?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    if let Some(size) = style.size_half_points {
        push_bounded(xml, " fo:font-size=\"", max_content_bytes)?;
        push_bounded(xml, &(size / 2).to_string(), max_content_bytes)?;
        if size % 2 != 0 {
            push_bounded(xml, ".5", max_content_bytes)?;
        }
        push_bounded(xml, "pt\"", max_content_bytes)?;
    }
    if let Some(family) = &style.font_family {
        push_bounded(xml, " fo:font-family=\"", max_content_bytes)?;
        push_escaped_attribute(xml, family, max_content_bytes)?;
        push_bounded(xml, "\"", max_content_bytes)?;
    }
    if let Some(super_sub) = style.super_sub {
        push_bounded(
            xml,
            if super_sub {
                " style:text-position=\"super\""
            } else {
                " style:text-position=\"sub\""
            },
            max_content_bytes,
        )?;
    }
    if let Some(all_caps) = style.all_caps {
        push_bounded(
            xml,
            if all_caps {
                " fo:text-transform=\"uppercase\""
            } else {
                " fo:text-transform=\"none\""
            },
            max_content_bytes,
        )?;
    }
    if let Some(small_caps) = style.small_caps {
        push_bounded(
            xml,
            if small_caps {
                " fo:font-variant=\"small-caps\""
            } else {
                " fo:font-variant=\"normal\""
            },
            max_content_bytes,
        )?;
    }
    Ok(())
}

fn default_styles_xml(
    defaults: Option<&DocumentDefaults>,
    styles: &DefinitionMap<StyleId, Style>,
    named_styles: &BTreeMap<StyleId, String>,
    named_paragraph_style_names: &BTreeMap<StyleId, String>,
    reporter: &mut Reporter,
    max_content_bytes: usize,
) -> Result<String, OdfError> {
    let mut body = String::new();
    if let Some(defaults) = defaults {
        default_style_defaults(defaults, &mut body, reporter, max_content_bytes)?;
    }
    named_character_styles(styles, named_styles, &mut body, reporter, max_content_bytes)?;
    named_paragraph_styles(
        styles,
        named_paragraph_style_names,
        &mut body,
        reporter,
        max_content_bytes,
    )?;
    if body.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("<office:styles>{body}</office:styles>"))
}

fn default_style_defaults(
    defaults: &DocumentDefaults,
    body: &mut String,
    reporter: &mut Reporter,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    if let Some(paragraph) = &defaults.paragraph {
        let mut remainder = paragraph.clone();
        let alignment = remainder.alignment.take().map(OdtParagraphAlignment::from);
        if remainder != ParagraphProperties::default() {
            reporter.record(
                "odt.export.document_defaults.paragraph",
                ModelOutcome::Omitted,
            );
        }
        if let Some(alignment) = alignment {
            push_bounded(
                body,
                "<style:default-style style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"",
                max_content_bytes,
            )?;
            push_bounded(body, alignment.value(), max_content_bytes)?;
            push_bounded(body, "\"/></style:default-style>", max_content_bytes)?;
        }
    }
    if let Some(run) = &defaults.run {
        let (style, remainder) = split_run_properties(run);
        if remainder != RunProperties::default() {
            reporter.record("odt.export.document_defaults.run", ModelOutcome::Omitted);
        }
        if !style.is_empty() {
            push_bounded(
                body,
                "<style:default-style style:family=\"text\"><style:text-properties",
                max_content_bytes,
            )?;
            push_run_text_properties(body, &style, max_content_bytes)?;
            push_bounded(body, "/></style:default-style>", max_content_bytes)?;
        }
    }
    Ok(())
}

fn named_character_styles(
    styles: &DefinitionMap<StyleId, Style>,
    named_styles: &BTreeMap<StyleId, String>,
    body: &mut String,
    reporter: &mut Reporter,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    for (id, name) in named_styles.iter() {
        let Some(style) = styles.get(id) else {
            continue;
        };
        if style_has_common_unsupported_detail(style) || style.paragraph.is_some() {
            reporter.record("odt.export.character_style", ModelOutcome::Degraded);
        }
        let (run_style, remainder) = style
            .run
            .as_ref()
            .map(split_run_properties)
            .unwrap_or_default();
        if remainder != RunProperties::default() {
            reporter.record("odt.export.character_style.run", ModelOutcome::Omitted);
        }
        push_bounded(
            body,
            "<style:style style:family=\"text\" style:name=\"",
            max_content_bytes,
        )?;
        push_escaped_attribute(body, name, max_content_bytes)?;
        push_bounded(body, "\">", max_content_bytes)?;
        if !run_style.is_empty() {
            push_bounded(body, "<style:text-properties", max_content_bytes)?;
            push_run_text_properties(body, &run_style, max_content_bytes)?;
            push_bounded(body, "/>", max_content_bytes)?;
        }
        push_bounded(body, "</style:style>", max_content_bytes)?;
    }
    Ok(())
}

fn named_paragraph_styles(
    styles: &DefinitionMap<StyleId, Style>,
    named_paragraph_styles: &BTreeMap<StyleId, String>,
    body: &mut String,
    reporter: &mut Reporter,
    max_content_bytes: usize,
) -> Result<(), OdfError> {
    for (id, name) in named_paragraph_styles.iter() {
        let Some(style) = styles.get(id) else {
            continue;
        };
        if style_has_common_unsupported_detail(style) || style.run.is_some() {
            reporter.record("odt.export.paragraph_style", ModelOutcome::Degraded);
        }
        let mut remainder = style.paragraph.clone().unwrap_or_default();
        remainder.style_ref = None;
        let dropped_outline = remainder.outline_level.take().is_some();
        let dropped_numbering = remainder.numbering.take().is_some();
        let paragraph_style = split_paragraph_properties(&mut remainder);
        if dropped_outline || dropped_numbering || remainder != ParagraphProperties::default() {
            reporter.record(
                "odt.export.paragraph_style.paragraph",
                ModelOutcome::Omitted,
            );
        }
        push_bounded(
            body,
            "<style:style style:family=\"paragraph\" style:name=\"",
            max_content_bytes,
        )?;
        push_escaped_attribute(body, name, max_content_bytes)?;
        push_bounded(body, "\">", max_content_bytes)?;
        if !paragraph_style.is_empty() {
            push_bounded(body, "<style:paragraph-properties", max_content_bytes)?;
            push_paragraph_properties(body, &paragraph_style, max_content_bytes)?;
            push_bounded(body, "/>", max_content_bytes)?;
        }
        push_bounded(body, "</style:style>", max_content_bytes)?;
    }
    Ok(())
}

fn style_has_common_unsupported_detail(style: &Style) -> bool {
    style.is_default
        || style.aliases.is_some()
        || style.based_on.is_some()
        || style.next.is_some()
        || style.link.is_some()
        || style.hidden
        || style.ui_priority.is_some()
        || style.semi_hidden
        || style.unhide_when_used
        || style.q_format
        || style.locked
        || style.table.is_some()
        || style.table_row.is_some()
        || style.table_cell.is_some()
        || !style.conditional.is_empty()
}

fn push_escaped_attribute(
    output: &mut String,
    value: &str,
    allowed: usize,
) -> Result<(), OdfError> {
    if !value.chars().all(is_xml_character) {
        return Err(OdfError::InvalidXmlCharacter);
    }
    let escaped = quick_xml::escape::escape(value);
    if escaped.contains(['\t', '\n', '\r']) {
        let numeric = escaped
            .replace('\t', "&#9;")
            .replace('\n', "&#10;")
            .replace('\r', "&#13;");
        return push_bounded(output, &numeric, allowed);
    }
    push_bounded(output, escaped.as_ref(), allowed)
}

fn push_bounded(output: &mut String, value: &str, allowed: usize) -> Result<(), OdfError> {
    let observed = output
        .len()
        .checked_add(value.len())
        .ok_or(OdfError::LimitExceeded {
            limit: "odt_export_content_bytes",
            observed: usize::MAX,
            allowed,
        })?;
    enforce("odt_export_content_bytes", observed, allowed)?;
    output.push_str(value);
    Ok(())
}

pub fn write_odt(document: &Document, limits: OdfExportLimits) -> Result<OdtExport, OdfError> {
    write_odt_impl(document, limits, BTreeMap::new(), None, CONTENT_HEADER)
}

pub fn write_odt_with_retained_parts(
    document: &Document,
    retained: &crate::docs::odf::OdfRetainedParts,
    limits: OdfExportLimits,
) -> Result<OdtExport, OdfError> {
    let used = referenced_retained_parts(document, retained);
    let mut available_media = BTreeMap::new();
    for (id, media) in document.definitions().media.iter() {
        let name = crate::docs::odf::package::normalized_part_path(&media.part_name);
        if used.parts.contains_key(&name) {
            available_media.insert(*id, name);
        }
    }
    write_odt_impl(
        document,
        limits,
        available_media,
        Some(&used),
        CONTENT_HEADER_PRESERVING,
    )
}

pub fn referenced_retained_parts(
    document: &Document,
    retained: &crate::docs::odf::OdfRetainedParts,
) -> crate::docs::odf::OdfRetainedParts {
    let mut used = crate::docs::odf::OdfRetainedParts::default();
    for (_, media) in document.definitions().media.iter() {
        let name = crate::docs::odf::package::normalized_part_path(&media.part_name);
        if crate::docs::odf::package::is_unsafe_retained_name(&name) {
            continue;
        }
        if let Some(part) = retained.parts.get(&name) {
            used.parts.entry(name).or_insert_with(|| part.clone());
        }
    }
    for (name, part) in &retained.unknown {
        if !crate::docs::odf::package::is_unsafe_retained_name(name)
            && !used.parts.contains_key(name)
        {
            used.unknown.insert(name.clone(), part.clone());
        }
    }
    used
}

fn write_odt_impl(
    document: &Document,
    limits: OdfExportLimits,
    available_media: BTreeMap<MediaId, String>,
    retained: Option<&crate::docs::odf::OdfRetainedParts>,
    content_header: &str,
) -> Result<OdtExport, OdfError> {
    limits.validate()?;
    document.validate().map_err(|_| OdfError::InvalidModel)?;
    let mut writer = Writer::new(limits)?;
    writer.available_media = available_media;
    writer.drawing_namespaces_available = retained.is_some();
    writer.register_numbering(document.definitions());
    writer.register_notes(document.definitions());
    writer.register_bookmarks(document.definitions());
    writer.register_named_styles(document.definitions());
    writer.register_revisions(document);
    let mut definition_remainder = document.definitions().clone();
    definition_remainder.abstract_numbering = Default::default();
    definition_remainder.numbering = Default::default();
    definition_remainder.footnotes = Default::default();
    definition_remainder.endnotes = Default::default();
    definition_remainder.document_defaults = Default::default();
    definition_remainder.styles = Default::default();
    if definition_remainder != Definitions::default() {
        writer
            .reporter
            .record("odt.export.definitions", ModelOutcome::Omitted);
    }
    if document.background().is_some() {
        writer
            .reporter
            .record("odt.export.background", ModelOutcome::Omitted);
    }
    if let Some(properties) = document.properties() {
        if properties.custom.iter().any(|property| {
            matches!(
                property.value,
                crate::docs::model::v1::CustomValue::Other { .. }
            )
        }) || properties.app.company.is_some()
            || properties.app.manager.is_some()
            || properties.app.template.is_some()
            || properties.app.characters.is_some()
            || properties.app.paragraphs.is_some()
        {
            writer.reporter.record(
                "odt.export.document_properties.unsupported",
                ModelOutcome::Omitted,
            );
        }
        if properties.core.last_modified_by.is_some()
            || properties.core.revision.is_some()
            || properties.core.last_printed.is_some()
            || properties.core.category.is_some()
            || properties.core.content_status.is_some()
            || properties.core.version.is_some()
        {
            writer.reporter.record(
                "odt.export.document_properties.core_unsupported",
                ModelOutcome::Omitted,
            );
        }
    }
    writer.write_tracked_changes()?;
    writer.write_forms()?;
    writer.write_blocks(document.body(), 0)?;
    writer.report_unreferenced_notes();
    if writer.paragraphs_written == 0 {
        writer.push("<text:p/>")?;
    }
    writer.push(CONTENT_SUFFIX)?;
    let master_page = writer.render_master_page(document)?;
    let default_styles = default_styles_xml(
        document.definitions().document_defaults.as_ref(),
        &document.definitions().styles,
        &writer.named_styles,
        &writer.named_paragraph_styles,
        &mut writer.reporter,
        limits.max_content_bytes,
    )?;
    let styles = automatic_styles_xml(
        &writer.body_styles,
        &writer.list_styles,
        limits.max_content_bytes,
    )?;
    let master_automatic_styles = automatic_styles_body(
        &writer.master_styles,
        &used_list_styles(&writer.list_styles, &writer.master_styles.lists),
        limits.max_content_bytes,
    )?;
    let gradient_defs = gradient_definitions_xml(&writer.gradient_defs, limits.max_content_bytes)?;
    let dash_defs = dash_definitions_xml(&writer.dash_defs, limits.max_content_bytes)?;
    let draw_defs = format!("{gradient_defs}{dash_defs}");
    let has_draw_defs = !writer.gradient_defs.is_empty() || !writer.dash_defs.is_empty();
    let office_styles = combine_office_styles(default_styles, &draw_defs);
    let content_len = content_header
        .len()
        .checked_add(styles.len())
        .and_then(|value| value.checked_add(writer.xml.len()))
        .and_then(|value| value.checked_add(master_page.total_len()))
        .and_then(|value| value.checked_add(master_automatic_styles.len()))
        .and_then(|value| value.checked_add(office_styles.len()))
        .ok_or(OdfError::LimitExceeded {
            limit: "odt_export_content_bytes",
            observed: usize::MAX,
            allowed: limits.max_content_bytes,
        })?;
    enforce(
        "odt_export_content_bytes",
        content_len,
        limits.max_content_bytes,
    )?;
    let mut content = String::with_capacity(content_len);
    content.push_str(content_header);
    content.push_str(&styles);
    content.push_str(&writer.xml);
    let content = content.into_bytes();
    let report = writer.reporter.finish();
    let metadata = document
        .properties()
        .filter(|properties| !properties.is_empty())
        .map(metadata_xml)
        .transpose()?;
    let page_styles = page_styles_xml(
        document,
        &master_page,
        &master_automatic_styles,
        &office_styles,
        has_draw_defs,
    );
    let empty_retained = crate::docs::odf::OdfRetainedParts::default();
    let bytes = package(
        &content,
        page_styles.as_deref(),
        metadata.as_deref(),
        retained.unwrap_or(&empty_retained),
        limits,
    )?;
    Ok(OdtExport { bytes, report })
}

fn package(
    content: &[u8],
    page_styles: Option<&[u8]>,
    metadata: Option<&[u8]>,
    retained: &crate::docs::odf::OdfRetainedParts,
    limits: OdfExportLimits,
) -> Result<Vec<u8>, OdfError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file(MIMETYPE_PART, stored)
        .map_err(|_| OdfError::SerializationFailed)?;
    zip.write_all(ODT_MIME.as_bytes())
        .map_err(|_| OdfError::SerializationFailed)?;
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file(crate::docs::odf::CONTENT_PART, deflated)
        .map_err(|_| OdfError::SerializationFailed)?;
    zip.write_all(content)
        .map_err(|_| OdfError::SerializationFailed)?;
    if let Some(page_styles) = page_styles {
        zip.start_file(crate::docs::odf::STYLES_PART, deflated)
            .map_err(|_| OdfError::SerializationFailed)?;
        zip.write_all(page_styles)
            .map_err(|_| OdfError::SerializationFailed)?;
    }
    if let Some(metadata) = metadata {
        zip.start_file(META_PART, deflated)
            .map_err(|_| OdfError::SerializationFailed)?;
        zip.write_all(metadata)
            .map_err(|_| OdfError::SerializationFailed)?;
    }
    for (name, part) in retained.parts.iter().chain(retained.unknown.iter()) {
        zip.start_file(name.as_str(), stored)
            .map_err(|_| OdfError::SerializationFailed)?;
        zip.write_all(&part.bytes)
            .map_err(|_| OdfError::SerializationFailed)?;
    }
    zip.start_file(MANIFEST_PART, deflated)
        .map_err(|_| OdfError::SerializationFailed)?;
    zip.write_all(&build_manifest(
        page_styles.is_some(),
        metadata.is_some(),
        retained,
    ))
    .map_err(|_| OdfError::SerializationFailed)?;
    let bytes = zip
        .finish()
        .map_err(|_| OdfError::SerializationFailed)?
        .into_inner();
    enforce(
        "odt_export_package_bytes",
        bytes.len(),
        limits.max_package_bytes,
    )?;
    Ok(bytes)
}

fn box_shape_element(geometry: ShapeGeometry) -> Option<&'static str> {
    match geometry {
        ShapeGeometry::Rectangle => Some("draw:rect"),
        ShapeGeometry::Ellipse => Some("draw:ellipse"),
        _ => None,
    }
}

fn single_box_shape(group: &WordprocessingGroup) -> Option<(&GroupShape, &'static str)> {
    let [GroupChild::Shape(shape)] = group.children.as_slice() else {
        return None;
    };
    let element = box_shape_element(shape.geometry)?;
    if shape.preset.is_some() || !shape.adjustments.is_empty() {
        return None;
    }
    let origin = PointEmu { x_emu: 0, y_emu: 0 };
    if shape.offset != origin || shape.extent != group.extent {
        return None;
    }
    let transform = &group.transform;
    let identity = transform.offset == origin
        && transform.extent == group.extent
        && transform.child_offset == origin
        && transform.child_extent == group.extent
        && !transform.flip_h
        && !transform.flip_v
        && transform.rotation.is_none();
    identity.then_some((shape, element))
}

fn single_line_shape(group: &WordprocessingGroup) -> Option<&GroupShape> {
    let [GroupChild::Shape(shape)] = group.children.as_slice() else {
        return None;
    };
    if shape.geometry != ShapeGeometry::Line
        || shape.preset.is_some()
        || !shape.adjustments.is_empty()
        || shape.rotation.is_some()
    {
        return None;
    }
    let origin = PointEmu { x_emu: 0, y_emu: 0 };
    if shape.offset != origin || shape.extent != group.extent {
        return None;
    }
    let transform = &group.transform;
    let identity = transform.offset == origin
        && transform.extent == group.extent
        && transform.child_offset == origin
        && transform.child_extent == group.extent
        && !transform.flip_h
        && !transform.flip_v
        && transform.rotation.is_none();
    identity.then_some(shape)
}

fn group_child_is_supported(
    child: &GroupChild,
    available_media: &BTreeMap<MediaId, String>,
) -> bool {
    let shape = match child {
        GroupChild::Shape(shape) => shape,
        GroupChild::Group(nested) => return nested_group_is_supported(nested, available_media),
        GroupChild::Picture(picture) => {
            return picture.crop.is_none()
                && picture.border.is_none()
                && !picture.flip_h
                && !picture.flip_v
                && picture.rotation.is_none()
                && available_media.contains_key(&picture.media);
        }
        _ => return false,
    };
    if shape.preset.is_some() || !shape.adjustments.is_empty() || shape.rotation.is_some() {
        return false;
    }
    match shape.geometry {
        ShapeGeometry::Line => true,
        _ => box_shape_element(shape.geometry).is_some() && !shape.flip_h && !shape.flip_v,
    }
}

fn nested_group_is_supported(
    group: &WordprocessingGroup,
    available_media: &BTreeMap<MediaId, String>,
) -> bool {
    if group.anchor.is_some() || group.relative_height.is_some() || group.children.is_empty() {
        return false;
    }
    let origin = PointEmu { x_emu: 0, y_emu: 0 };
    let transform = &group.transform;
    let identity_scale = transform.child_offset == origin
        && transform.child_extent == group.extent
        && transform.extent == group.extent
        && !transform.flip_h
        && !transform.flip_v
        && transform.rotation.is_none();
    identity_scale
        && group
            .children
            .iter()
            .all(|child| group_child_is_supported(child, available_media))
}

fn group_child_emittable(child: &GroupChild, available_media: &BTreeMap<MediaId, String>) -> bool {
    match child {
        GroupChild::Shape(_) | GroupChild::Picture(_) => {
            group_child_is_supported(child, available_media)
        }
        GroupChild::Group(nested) => nested_group_emittable(nested, available_media),
        _ => false,
    }
}

fn nested_group_emittable(
    group: &WordprocessingGroup,
    available_media: &BTreeMap<MediaId, String>,
) -> bool {
    if group.anchor.is_some() || group.relative_height.is_some() {
        return false;
    }
    let origin = PointEmu { x_emu: 0, y_emu: 0 };
    let transform = &group.transform;
    let identity_scale = transform.child_offset == origin
        && transform.child_extent == group.extent
        && transform.extent == group.extent
        && !transform.flip_h
        && !transform.flip_v
        && transform.rotation.is_none();
    identity_scale
        && group
            .children
            .iter()
            .any(|child| group_child_emittable(child, available_media))
}

fn top_group_emittable(
    group: &WordprocessingGroup,
    available_media: &BTreeMap<MediaId, String>,
) -> bool {
    if group.anchor.is_none() {
        return false;
    }
    let origin = PointEmu { x_emu: 0, y_emu: 0 };
    let transform = &group.transform;
    let identity = transform.offset == origin
        && transform.extent == group.extent
        && transform.child_offset == origin
        && transform.child_extent == group.extent
        && !transform.flip_h
        && !transform.flip_v
        && transform.rotation.is_none();
    identity
        && group
            .children
            .iter()
            .any(|child| group_child_emittable(child, available_media))
}

fn line_endpoints(
    origin_x: i64,
    origin_y: i64,
    width: i64,
    height: i64,
    flip_h: bool,
    flip_v: bool,
) -> (i64, i64, i64, i64) {
    let (x1, x2) = if flip_h {
        (origin_x + width, origin_x)
    } else {
        (origin_x, origin_x + width)
    };
    let (y1, y2) = if flip_v {
        (origin_y + height, origin_y)
    } else {
        (origin_y, origin_y + height)
    };
    (x1, y1, x2, y2)
}

fn horizontal_pos_name(position: HorizontalPosition) -> Option<&'static str> {
    match position {
        HorizontalPosition::Offset(_) => None,
        HorizontalPosition::Align(HorizontalAlign::Left) => Some("left"),
        HorizontalPosition::Align(HorizontalAlign::Center) => Some("center"),
        HorizontalPosition::Align(HorizontalAlign::Right) => Some("right"),
        HorizontalPosition::Align(HorizontalAlign::Inside) => Some("inside"),
        HorizontalPosition::Align(HorizontalAlign::Outside) => Some("outside"),
    }
}

fn vertical_pos_name(position: VerticalPosition) -> Option<&'static str> {
    match position {
        VerticalPosition::Offset(_) => None,
        VerticalPosition::Align(VerticalAlign::Top) => Some("top"),
        VerticalPosition::Align(VerticalAlign::Center) => Some("middle"),
        VerticalPosition::Align(VerticalAlign::Bottom) => Some("bottom"),
        VerticalPosition::Align(VerticalAlign::Inside) => Some("top"),
        VerticalPosition::Align(VerticalAlign::Outside) => Some("bottom"),
    }
}

fn horizontal_rel_name(anchor_type: &str, rel: HorizontalAnchor) -> Option<&'static str> {
    let paragraph = anchor_type == "paragraph";
    let default = if paragraph {
        HorizontalAnchor::Column
    } else {
        HorizontalAnchor::Page
    };
    if rel == default {
        return None;
    }
    match rel {
        HorizontalAnchor::Page => Some("page"),
        HorizontalAnchor::Column => Some("paragraph"),
        HorizontalAnchor::Character => Some("char"),
        HorizontalAnchor::Margin => Some(if paragraph {
            "paragraph-content"
        } else {
            "page-content"
        }),
        HorizontalAnchor::LeftMargin => Some(if paragraph {
            "paragraph-start-margin"
        } else {
            "page-start-margin"
        }),
        HorizontalAnchor::RightMargin => Some(if paragraph {
            "paragraph-end-margin"
        } else {
            "page-end-margin"
        }),
        HorizontalAnchor::InsideMargin | HorizontalAnchor::OutsideMargin => None,
    }
}

fn vertical_rel_name(anchor_type: &str, rel: VerticalAnchor) -> Option<&'static str> {
    let default = if anchor_type == "paragraph" {
        VerticalAnchor::Paragraph
    } else {
        VerticalAnchor::Page
    };
    if rel == default {
        return None;
    }
    match rel {
        VerticalAnchor::Page => Some("page"),
        VerticalAnchor::Margin => Some("page-content"),
        VerticalAnchor::Paragraph => Some("paragraph"),
        VerticalAnchor::Line => Some("line"),
        VerticalAnchor::TopMargin
        | VerticalAnchor::BottomMargin
        | VerticalAnchor::InsideMargin
        | VerticalAnchor::OutsideMargin => None,
    }
}

fn horizontal_position_offset(position: HorizontalPosition) -> Option<i64> {
    match position {
        HorizontalPosition::Offset(value) => Some(value),
        HorizontalPosition::Align(_) => None,
    }
}

fn vertical_position_offset(position: VerticalPosition) -> Option<i64> {
    match position {
        VerticalPosition::Offset(value) => Some(value),
        VerticalPosition::Align(_) => None,
    }
}

fn emu_to_cm(emu: i64) -> String {
    let centimetres = (emu as f64 / 360_000.0 * 10_000.0).floor() / 10_000.0;
    format!("{centimetres:.4}cm")
}

fn emu_snapped_to_cm(emu: i64) -> i64 {
    let cm = emu_to_cm(emu);
    let number: f64 = cm.trim_end_matches("cm").parse().unwrap_or(0.0);
    (number * 360_000.0).round() as i64
}

fn build_manifest(
    has_styles: bool,
    has_metadata: bool,
    retained: &crate::docs::odf::OdfRetainedParts,
) -> Vec<u8> {
    let mut manifest = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.4"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text" manifest:version="1.4"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>"#,
    );
    if has_styles {
        manifest.push_str(
            r#"<manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/>"#,
        );
    }
    if has_metadata {
        manifest.push_str(
            r#"<manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/>"#,
        );
    }
    for (name, part) in retained.parts.iter().chain(retained.unknown.iter()) {
        manifest.push_str("<manifest:file-entry manifest:full-path=\"");
        manifest.push_str(&quick_xml::escape::escape(name));
        manifest.push_str("\" manifest:media-type=\"");
        manifest.push_str(&quick_xml::escape::escape(&part.media_type));
        manifest.push_str("\"/>");
    }
    manifest.push_str("</manifest:manifest>");
    manifest.into_bytes()
}

#[derive(Default)]
struct MasterPageXml {
    default_header: Option<String>,
    even_header: Option<String>,
    default_footer: Option<String>,
    even_footer: Option<String>,
}

impl MasterPageXml {
    fn is_empty(&self) -> bool {
        self.default_header.is_none()
            && self.even_header.is_none()
            && self.default_footer.is_none()
            && self.even_footer.is_none()
    }

    fn total_len(&self) -> usize {
        [
            &self.default_header,
            &self.even_header,
            &self.default_footer,
            &self.even_footer,
        ]
        .into_iter()
        .flatten()
        .map(String::len)
        .sum()
    }
}

fn store_master_slot(slot: &mut Option<String>, fragment: String, reporter: &mut Reporter) {
    if fragment.is_empty() {
        return;
    }
    if slot.is_some() {
        reporter.record("odt.export.header_footer.duplicate", ModelOutcome::Omitted);
        return;
    }
    *slot = Some(fragment);
}

fn page_styles_xml(
    document: &Document,
    master: &MasterPageXml,
    master_automatic_styles: &str,
    office_styles: &str,
    has_draw_defs: bool,
) -> Option<Vec<u8>> {
    let section = document.definitions().sections.first();
    if section.is_none() && office_styles.is_empty() {
        return None;
    }
    let page_layout = section.map(page_layout_xml).unwrap_or_default();
    let automatic_styles = if page_layout.is_empty() && master_automatic_styles.is_empty() {
        String::new()
    } else {
        format!(
            "<office:automatic-styles>{page_layout}{master_automatic_styles}</office:automatic-styles>"
        )
    };
    let master_styles = master_styles_xml(master);
    let namespaces = styles_namespaces(master, master_automatic_styles, has_draw_defs);
    Some(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-styles xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\"{namespaces} office:version=\"1.4\">{office_styles}{automatic_styles}{master_styles}</office:document-styles>").into_bytes())
}

fn styles_namespaces(
    master: &MasterPageXml,
    master_automatic_styles: &str,
    has_draw_defs: bool,
) -> String {
    let uses = |prefix: &str| {
        master_automatic_styles.contains(prefix)
            || [
                &master.default_header,
                &master.even_header,
                &master.default_footer,
                &master.even_footer,
            ]
            .into_iter()
            .flatten()
            .any(|fragment| fragment.contains(prefix))
    };
    let mut xml = String::new();
    if has_draw_defs || uses("draw:") {
        xml.push_str(" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\"");
    }
    if !master.is_empty() {
        xml.push_str(" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\"");
    }
    if uses("table:") {
        xml.push_str(" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"");
    }
    if uses("svg:") {
        xml.push_str(" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"");
    }
    if uses("xlink:") {
        xml.push_str(" xmlns:xlink=\"http://www.w3.org/1999/xlink\"");
    }
    xml
}

fn gradient_definitions_xml(
    defs: &BTreeSet<OdtGradientDef>,
    max_content_bytes: usize,
) -> Result<String, OdfError> {
    let mut xml = String::new();
    for def in defs {
        push_bounded(&mut xml, "<draw:gradient draw:name=\"", max_content_bytes)?;
        push_bounded(&mut xml, &def.name(), max_content_bytes)?;
        push_bounded(&mut xml, "\" draw:style=\"", max_content_bytes)?;
        push_bounded(&mut xml, def.style, max_content_bytes)?;
        push_bounded(&mut xml, "\" draw:start-color=\"#", max_content_bytes)?;
        push_bounded(
            &mut xml,
            &format!("{:02x}{:02x}{:02x}", def.start.0, def.start.1, def.start.2),
            max_content_bytes,
        )?;
        push_bounded(&mut xml, "\" draw:end-color=\"#", max_content_bytes)?;
        push_bounded(
            &mut xml,
            &format!("{:02x}{:02x}{:02x}", def.end.0, def.end.1, def.end.2),
            max_content_bytes,
        )?;
        push_bounded(
            &mut xml,
            "\" draw:start-intensity=\"100%\" draw:end-intensity=\"100%\" draw:angle=\"",
            max_content_bytes,
        )?;
        push_bounded(&mut xml, &def.angle_tenths.to_string(), max_content_bytes)?;
        push_bounded(&mut xml, "\" draw:border=\"0%\"/>", max_content_bytes)?;
    }
    Ok(xml)
}

fn dash_definitions_xml(
    defs: &BTreeSet<OdtDashDef>,
    max_content_bytes: usize,
) -> Result<String, OdfError> {
    let mut xml = String::new();
    for def in defs {
        push_bounded(
            &mut xml,
            "<draw:stroke-dash draw:name=\"",
            max_content_bytes,
        )?;
        push_bounded(&mut xml, &def.name(), max_content_bytes)?;
        push_bounded(&mut xml, "\" draw:style=\"", max_content_bytes)?;
        push_bounded(
            &mut xml,
            if def.round { "round" } else { "rect" },
            max_content_bytes,
        )?;
        push_bounded(&mut xml, "\" draw:dots1=\"", max_content_bytes)?;
        push_bounded(&mut xml, &def.dots1.to_string(), max_content_bytes)?;
        push_bounded(&mut xml, "\" draw:dots1-length=\"", max_content_bytes)?;
        push_bounded(&mut xml, &emu_to_cm(def.dots1_len_emu), max_content_bytes)?;
        push_bounded(&mut xml, "\"", max_content_bytes)?;
        if def.dots2 > 0 {
            push_bounded(&mut xml, " draw:dots2=\"", max_content_bytes)?;
            push_bounded(&mut xml, &def.dots2.to_string(), max_content_bytes)?;
            push_bounded(&mut xml, "\" draw:dots2-length=\"", max_content_bytes)?;
            push_bounded(&mut xml, &emu_to_cm(def.dots2_len_emu), max_content_bytes)?;
            push_bounded(&mut xml, "\"", max_content_bytes)?;
        }
        push_bounded(&mut xml, " draw:distance=\"", max_content_bytes)?;
        push_bounded(&mut xml, &emu_to_cm(def.distance_emu), max_content_bytes)?;
        push_bounded(&mut xml, "\"/>", max_content_bytes)?;
    }
    Ok(xml)
}

fn combine_office_styles(default_styles: String, draw_defs: &str) -> String {
    if draw_defs.is_empty() {
        return default_styles;
    }
    match default_styles.strip_suffix("</office:styles>") {
        Some(prefix) => format!("{prefix}{draw_defs}</office:styles>"),
        None => format!("<office:styles>{draw_defs}</office:styles>"),
    }
}

fn page_layout_xml(section: &crate::docs::model::v1::SectionBoundary) -> String {
    let cm = |twips: i32| format!("{:.4}cm", f64::from(twips) * 2.54 / 1440.0);
    let orientation = matches!(
        section.orientation,
        Some(crate::docs::model::v1::PageOrientation::Landscape)
    )
    .then_some("landscape")
    .unwrap_or("portrait");
    let gap = section
        .columns
        .space_twips
        .map(|value| format!(" fo:column-gap=\"{}\"", cm(value)))
        .unwrap_or_default();
    let separator = section
        .columns
        .separator
        .map(|value| {
            format!(
                " style:column-sep=\"{}\"",
                if value { "true" } else { "false" }
            )
        })
        .unwrap_or_default();
    let writing_mode = section
        .text_direction
        .map(|value| {
            format!(
                " style:writing-mode=\"{}\"",
                match value {
                    crate::docs::model::v1::TextDirection::LrTb => "lr-tb",
                    crate::docs::model::v1::TextDirection::TbRl => "tb-rl",
                    crate::docs::model::v1::TextDirection::BtLr => "bt-lr",
                }
            )
        })
        .unwrap_or_default();
    format!(
        "<style:page-layout style:name=\"pm1\"><style:page-layout-properties fo:page-width=\"{}\" fo:page-height=\"{}\" fo:margin-top=\"{}\" fo:margin-bottom=\"{}\" fo:margin-left=\"{}\" fo:margin-right=\"{}\" style:print-orientation=\"{}\" style:column-count=\"{}\"{}{}{} /></style:page-layout>",
        cm(section.page_size.width_twips),
        cm(section.page_size.height_twips),
        cm(section.page_margins.top_twips),
        cm(section.page_margins.bottom_twips),
        cm(section.page_margins.start_twips),
        cm(section.page_margins.end_twips),
        orientation,
        section.columns.count,
        gap,
        separator,
        writing_mode
    )
}

fn master_styles_xml(master: &MasterPageXml) -> String {
    if master.is_empty() {
        return String::new();
    }
    let mut xml = String::from(
        "<office:master-styles><style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\">",
    );
    if let Some(fragment) = &master.default_header {
        xml.push_str("<style:header>");
        xml.push_str(fragment);
        xml.push_str("</style:header>");
    }
    if let Some(fragment) = &master.even_header {
        xml.push_str("<style:header-left>");
        xml.push_str(fragment);
        xml.push_str("</style:header-left>");
    }
    if let Some(fragment) = &master.default_footer {
        xml.push_str("<style:footer>");
        xml.push_str(fragment);
        xml.push_str("</style:footer>");
    }
    if let Some(fragment) = &master.even_footer {
        xml.push_str("<style:footer-left>");
        xml.push_str(fragment);
        xml.push_str("</style:footer-left>");
    }
    xml.push_str("</style:master-page></office:master-styles>");
    xml
}

fn metadata_xml(
    properties: &crate::docs::model::v1::DocumentProperties,
) -> Result<Vec<u8>, OdfError> {
    use quick_xml::escape::escape;
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" office:version="1.4"><office:meta>"#,
    );
    let mut field = |tag: &str, value: &Option<String>| {
        if let Some(value) = value {
            xml.push('<');
            xml.push_str(tag);
            xml.push('>');
            xml.push_str(&escape(value));
            xml.push_str("</");
            xml.push_str(tag);
            xml.push('>');
        }
    };
    field("dc:title", &properties.core.title);
    field("dc:subject", &properties.core.subject);
    field("dc:creator", &properties.core.creator);
    field("dc:description", &properties.core.description);
    field("dc:language", &properties.core.language);
    field("meta:creation-date", &properties.core.created);
    field("dc:date", &properties.core.modified);
    if let Some(value) = &properties.core.keywords {
        field("meta:keyword", &Some(value.clone()));
    }
    if let Some(value) = &properties.app.application {
        field("meta:generator", &Some(value.clone()));
    }
    if let Some(value) = properties.app.pages {
        xml.push_str(&format!(
            "<meta:document-statistic meta:page-count=\"{value}\"/>"
        ));
    }
    if let Some(value) = properties.app.words {
        xml.push_str(&format!(
            "<meta:document-statistic meta:word-count=\"{value}\"/>"
        ));
    }
    if let Some(value) = properties.app.total_time {
        let hours = value / 60;
        let minutes = value % 60;
        xml.push_str(&format!(
            "<meta:editing-duration>PT{hours}H{minutes}M</meta:editing-duration>"
        ));
    }
    for property in &properties.custom {
        let (kind, value) = match &property.value {
            crate::docs::model::v1::CustomValue::Text { value } => ("string", value.clone()),
            crate::docs::model::v1::CustomValue::I4 { value } => ("long", value.to_string()),
            crate::docs::model::v1::CustomValue::R8 { value } => ("float", value.clone()),
            crate::docs::model::v1::CustomValue::Bool { value } => ("boolean", value.to_string()),
            crate::docs::model::v1::CustomValue::FileTime { value } => ("date", value.clone()),
            crate::docs::model::v1::CustomValue::Other { value, .. } => ("string", value.clone()),
        };
        xml.push_str("<meta:user-defined meta:name=\"");
        xml.push_str(&escape(&property.name));
        xml.push_str("\" meta:value-type=\"");
        xml.push_str(kind);
        xml.push_str("\">");
        xml.push_str(&escape(&value));
        xml.push_str("</meta:user-defined>");
    }
    xml.push_str("</office:meta></office:document-meta>");
    Ok(xml.into_bytes())
}

fn checked_add(
    value: usize,
    add: usize,
    limit: &'static str,
    allowed: usize,
) -> Result<usize, OdfError> {
    let observed = value.checked_add(add).ok_or(OdfError::LimitExceeded {
        limit,
        observed: usize::MAX,
        allowed,
    })?;
    enforce(limit, observed, allowed)?;
    Ok(observed)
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

fn is_xml_character(character: char) -> bool {
    matches!(
        character as u32,
        0x09 | 0x0a | 0x0d | 0x20..=0xd7ff | 0xe000..=0xfffd | 0x10000..=0x10ffff
    )
}

fn is_representable(value: &str) -> bool {
    value.chars().all(is_xml_character)
}

fn is_toc_sdt(sdt: &BlockSdt) -> bool {
    sdt.properties.control_kind == Some(SdtControlKind::BuildingBlockGallery)
        && sdt.properties.gallery.as_deref() == Some("Table of Contents")
}

fn field_projects_inlines(field: &Field) -> bool {
    match &field.kind {
        FieldKind::Page | FieldKind::NumPages | FieldKind::Date { .. } | FieldKind::Time { .. } => {
            false
        }
        FieldKind::Ref { bookmark } | FieldKind::PageRef { bookmark } => {
            !is_representable(bookmark)
        }
        FieldKind::Seq { name } => !is_representable(name),
        _ => true,
    }
}

#[derive(Clone, Debug)]
enum FormControlOut {
    Text,
    CheckBox(Option<bool>),
    DropDown(Vec<String>),
}

#[derive(Clone, Debug)]
struct RevisionRegion {
    change_id: String,
    author: Option<String>,
    date: Option<String>,
    deleted_text: Option<String>,
}

fn flatten_inline_text(inlines: &[InlineNode], reporter: &mut Reporter, budget: usize) -> String {
    let mut text = String::new();
    push_flattened_inlines(&mut text, inlines, reporter, budget);
    text
}

fn push_flattened_inlines(
    out: &mut String,
    inlines: &[InlineNode],
    reporter: &mut Reporter,
    budget: usize,
) {
    let Some(budget) = budget.checked_sub(1) else {
        reporter.record("odt.export.deleted_content.depth", ModelOutcome::Omitted);
        return;
    };
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => out.push_str(&run.text),
            InlineNode::Tab(_) => out.push('\t'),
            InlineNode::Break(_) => out.push('\n'),
            InlineNode::NoBreakHyphen(_) => out.push('\u{2011}'),
            InlineNode::SoftHyphen(_) => out.push('\u{00ad}'),
            InlineNode::Revision(revision) => {
                push_flattened_inlines(out, &revision.inlines, reporter, budget);
            }
            InlineNode::Sdt(sdt) => push_flattened_inlines(out, &sdt.inlines, reporter, budget),
            InlineNode::Hyperlink(link) => {
                reporter.record("odt.export.deleted_hyperlink", ModelOutcome::Degraded);
                push_flattened_inlines(out, &link.inlines, reporter, budget);
            }
            InlineNode::Field(field) => {
                reporter.record("odt.export.deleted_field", ModelOutcome::Degraded);
                push_flattened_inlines(out, &field.inlines, reporter, budget);
            }
            InlineNode::Symbol(symbol) => {
                reporter.record("odt.export.deleted_symbol_font", ModelOutcome::Degraded);
                if let Some(character) = char::from_u32(symbol.char) {
                    out.push(character);
                }
            }
            InlineNode::Math(math) => {
                reporter.record("odt.export.deleted_math", ModelOutcome::Degraded);
                out.push_str(&math.text);
            }
            InlineNode::PositionalTab(_) => {
                reporter.record("odt.export.deleted_positional_tab", ModelOutcome::Degraded);
                out.push('\t');
            }
            InlineNode::TextBox(text_box) => {
                reporter.record("odt.export.deleted_text_box", ModelOutcome::Degraded);
                push_flattened_blocks(out, &text_box.blocks, reporter, budget);
            }
            InlineNode::Group(group) => {
                reporter.record("odt.export.deleted_group", ModelOutcome::Degraded);
                push_flattened_group(out, &group.children, reporter, budget);
            }
            InlineNode::Drawing(_) | InlineNode::AnchoredDrawing(_) => {
                reporter.record("odt.export.deleted_drawing", ModelOutcome::Omitted);
            }
            InlineNode::EmbeddedObject(_) => {
                reporter.record("odt.export.deleted_embedded_object", ModelOutcome::Omitted);
            }
            InlineNode::HorizontalRule(_) => {
                reporter.record("odt.export.deleted_horizontal_rule", ModelOutcome::Omitted);
            }
            InlineNode::NoteReference(_) => {
                reporter.record("odt.export.deleted_note_reference", ModelOutcome::Omitted);
            }
            InlineNode::NoteNumberMark(_) => {
                reporter.record("odt.export.deleted_note_number_mark", ModelOutcome::Omitted);
            }
            InlineNode::BookmarkStart(_) | InlineNode::BookmarkEnd(_) => {
                reporter.record("odt.export.deleted_bookmark", ModelOutcome::Omitted);
            }
            InlineNode::CommentReference(_)
            | InlineNode::CommentRangeStart(_)
            | InlineNode::CommentRangeEnd(_) => {
                reporter.record("odt.export.deleted_comment_anchor", ModelOutcome::Omitted);
            }
            InlineNode::MoveRangeStart(_) | InlineNode::MoveRangeEnd(_) => {
                reporter.record("odt.export.deleted_move_range", ModelOutcome::Omitted);
            }
            InlineNode::FieldRangeStart(_) | InlineNode::FieldRangeEnd(_) => {
                reporter.record("odt.export.deleted_field_range", ModelOutcome::Omitted);
            }
        }
    }
}

fn push_flattened_blocks(
    out: &mut String,
    blocks: &[BlockNode],
    reporter: &mut Reporter,
    budget: usize,
) {
    let Some(budget) = budget.checked_sub(1) else {
        reporter.record("odt.export.deleted_content.depth", ModelOutcome::Omitted);
        return;
    };
    let mut first = true;
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if !first {
                    out.push('\n');
                }
                first = false;
                push_flattened_inlines(out, &paragraph.inlines, reporter, budget);
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    if !first {
                        out.push('\n');
                    }
                    first = false;
                    for (index, cell) in row.cells.iter().enumerate() {
                        if index != 0 {
                            out.push('\t');
                        }
                        push_flattened_blocks(out, &cell.blocks, reporter, budget);
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if !first {
                    out.push('\n');
                }
                first = false;
                push_flattened_blocks(out, &sdt.blocks, reporter, budget);
            }
            BlockNode::AltChunk(_) => {
                reporter.record("odt.export.deleted_alt_chunk", ModelOutcome::Omitted);
            }
        }
    }
}

fn push_flattened_group(
    out: &mut String,
    children: &[GroupChild],
    reporter: &mut Reporter,
    budget: usize,
) {
    let Some(budget) = budget.checked_sub(1) else {
        reporter.record("odt.export.deleted_content.depth", ModelOutcome::Omitted);
        return;
    };
    for child in children {
        match child {
            GroupChild::TextBox(text_box) => {
                push_flattened_blocks(out, &text_box.blocks, reporter, budget);
            }
            GroupChild::Group(group) => {
                push_flattened_group(out, &group.children, reporter, budget);
            }
            GroupChild::Picture(_) | GroupChild::Shape(_) => {
                reporter.record("odt.export.deleted_group_shape", ModelOutcome::Omitted);
            }
        }
    }
}

fn is_ncname(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use crate::docs::model::v1::{BlockNode, FontName, InlineNode, RgbColor};

    use super::*;
    use crate::docs::odf::{
        OdfImportLimits, OdfPackageLimits, OdfVersion, OdtPackage, import_content_xml,
    };

    const CORE: &[u8] = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.4"><office:body><office:text><text:p>one<text:s text:c="2"/>two<text:tab/>three<text:line-break/>four</text:p><text:h text:outline-level="2">Title</text:h></office:text></office:body></office:document-content>"#;

    fn core_document() -> Document {
        import_content_xml(CORE, OdfVersion::V1_4, OdfImportLimits::default())
            .unwrap()
            .document
    }

    #[test]
    fn core_subset_is_deterministic_valid_and_semantically_stable() {
        let document = core_document();
        let first = write_odt(&document, OdfExportLimits::default()).unwrap();
        let second = write_odt(&document, OdfExportLimits::default()).unwrap();
        assert_eq!(first.bytes, second.bytes);
        assert!(first.report.entries.is_empty());
        let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
        let reopened = package.import_document(OdfImportLimits::default()).unwrap();
        assert_eq!(reopened.document, document);
    }

    #[test]
    fn supported_direct_formatting_uses_deterministic_automatic_styles() {
        let mut document = core_document();
        let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
            panic!("paragraph")
        };
        paragraph.properties.alignment = Some(Alignment::Center);
        let InlineNode::Run(run) = &mut paragraph.inlines[0] else {
            panic!("run")
        };
        run.properties.bold = Some(true);
        run.properties.italic = Some(false);
        run.properties.underline = Some(true);
        run.properties.strike = Some(false);
        run.properties.color = Some(Color::Rgb(RgbColor {
            r: 0x1a,
            g: 0x2b,
            b: 0x3c,
        }));
        run.properties.size_half_points = Some(21);

        let first = write_odt(&document, OdfExportLimits::default()).unwrap();
        let second = write_odt(&document, OdfExportLimits::default()).unwrap();
        assert_eq!(first.bytes, second.bytes);
        assert!(first.report.entries.is_empty());

        let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
        let content =
            String::from_utf8(package.read_part(crate::docs::odf::CONTENT_PART).unwrap()).unwrap();
        assert!(content.contains(
            "<style:style style:name=\"P_center\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"center\"/></style:style>"
        ));
        assert!(content.contains(
            "<style:style style:name=\"T_b1_i0_u1_s0_c1a2b3c_z21\" style:family=\"text\"><style:text-properties fo:font-weight=\"bold\" fo:font-style=\"normal\" style:text-underline-style=\"solid\" style:text-line-through-style=\"none\" fo:color=\"#1a2b3c\" fo:font-size=\"10.5pt\"/></style:style>"
        ));
        assert!(content.contains("<text:p text:style-name=\"P_center\">"));
        assert!(content.contains("<text:span text:style-name=\"T_b1_i0_u1_s0_c1a2b3c_z21\">"));
        assert!(content.contains("</text:span>"));

        let reopened = package.import_document(OdfImportLimits::default()).unwrap();
        assert!(reopened.report.entries.is_empty());
        let BlockNode::Paragraph(reopened_paragraph) = &reopened.document.body()[0] else {
            panic!("reopened paragraph")
        };
        assert_eq!(
            reopened_paragraph.properties.alignment,
            Some(Alignment::Center)
        );
        assert!(reopened_paragraph.inlines.iter().any(|inline| {
            matches!(inline, InlineNode::Run(run)
                if run.properties.bold == Some(true)
                    && run.properties.italic == Some(false)
                    && run.properties.underline == Some(true)
                    && run.properties.strike == Some(false)
                    && run.properties.color == Some(Color::Rgb(RgbColor {
                        r: 0x1a,
                        g: 0x2b,
                        b: 0x3c,
                    }))
                    && run.properties.size_half_points == Some(21))
        }));
        let reexported = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
        let mut package = OdtPackage::open(&reexported.bytes, OdfPackageLimits::default()).unwrap();
        let reopened_again = package.import_document(OdfImportLimits::default()).unwrap();
        assert_eq!(reopened_again.document, reopened.document);
    }

    #[test]
    fn lists_are_deterministic_nested_and_semantically_stable() {
        let source = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.4"><office:automatic-styles><text:list-style style:name="Mixed"><text:list-level-style-bullet text:level="1" text:bullet-char="•"/><text:list-level-style-number text:level="2" style:num-format="a" style:num-prefix="(" style:num-suffix=")" text:start-value="3"/></text:list-style></office:automatic-styles><office:body><office:text><text:list text:style-name="Mixed"><text:list-item><text:p>outer</text:p><text:list><text:list-item><text:p>nested one</text:p></text:list-item><text:list-item><text:p>nested two</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p>second</text:p></text:list-item></text:list></office:text></office:body></office:document-content>"#;
        let document = import_content_xml(
            source.as_bytes(),
            OdfVersion::V1_4,
            OdfImportLimits::default(),
        )
        .unwrap()
        .document;
        let first = write_odt(&document, OdfExportLimits::default()).unwrap();
        let second = write_odt(&document, OdfExportLimits::default()).unwrap();
        assert_eq!(first.bytes, second.bytes);
        assert!(first.report.entries.is_empty(), "{:?}", first.report);

        let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
        let content =
            String::from_utf8(package.read_part(crate::docs::odf::CONTENT_PART).unwrap()).unwrap();
        assert!(content.contains("<text:list-style style:name=\"L_"));
        assert!(
            content.contains(
                "<text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"•\"/>"
            )
        );
        assert!(content.contains(
            "<text:list-level-style-number text:level=\"2\" style:num-format=\"a\" style:num-prefix=\"(\" style:num-suffix=\")\" text:start-value=\"3\"/>"
        ));
        assert!(content.contains(
            "<text:list-item><text:p>outer</text:p><text:list><text:list-item><text:p>nested<text:s/>one</text:p></text:list-item><text:list-item><text:p>nested<text:s/>two</text:p>"
        ));

        let reopened = package.import_document(OdfImportLimits::default()).unwrap();
        assert!(reopened.report.entries.is_empty(), "{:?}", reopened.report);
        let levels = reopened
            .document
            .body()
            .iter()
            .map(|block| match block {
                BlockNode::Paragraph(paragraph) => paragraph.properties.numbering.unwrap().level,
                _ => panic!("paragraph"),
            })
            .collect::<Vec<_>>();
        assert_eq!(levels, [0, 1, 1, 0]);
        let reexported = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
        assert_eq!(reexported.bytes, first.bytes);
    }

    #[test]
    fn tables_are_deterministic_nested_and_semantically_stable() {
        let source = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" office:version="1.4"><office:body><office:text><text:p>before</text:p><table:table><table:table-column table:number-columns-repeated="3"/><table:table-header-rows><table:table-row><table:table-cell><text:p>H1</text:p></table:table-cell><table:table-cell><text:p>H2</text:p></table:table-cell><table:table-cell><text:p>H3</text:p></table:table-cell></table:table-row></table:table-header-rows><table:table-row><table:table-cell table:number-columns-spanned="2" table:number-rows-spanned="2"><text:p>merged</text:p></table:table-cell><table:covered-table-cell/><table:table-cell><table:table><table:table-row><table:table-cell><text:p>nested</text:p></table:table-cell></table:table-row></table:table></table:table-cell></table:table-row><table:table-row><table:covered-table-cell table:number-columns-repeated="2"/><table:table-cell><text:p>lower</text:p></table:table-cell></table:table-row></table:table><text:p>after</text:p></office:text></office:body></office:document-content>"#;
        let imported = import_content_xml(
            source.as_bytes(),
            OdfVersion::V1_4,
            OdfImportLimits::default(),
        )
        .unwrap();
        assert!(imported.report.entries.is_empty(), "{:?}", imported.report);
        let document = imported.document;

        let first = write_odt(&document, OdfExportLimits::default()).unwrap();
        let second = write_odt(&document, OdfExportLimits::default()).unwrap();
        assert_eq!(first.bytes, second.bytes);
        assert!(first.report.entries.is_empty(), "{:?}", first.report);

        let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
        let content =
            String::from_utf8(package.read_part(crate::docs::odf::CONTENT_PART).unwrap()).unwrap();
        assert!(content.contains(
            "<table:table><table:table-column table:number-columns-repeated=\"3\"/><table:table-header-rows>"
        ));
        assert!(content.contains(
            "<table:table-cell table:number-columns-spanned=\"2\" table:number-rows-spanned=\"2\">"
        ));
        assert!(content.contains("<table:covered-table-cell/><table:covered-table-cell/>"));
        assert!(content.matches("<table:table>").count() >= 2);

        let reopened = package.import_document(OdfImportLimits::default()).unwrap();
        assert!(reopened.report.entries.is_empty(), "{:?}", reopened.report);
        assert_eq!(reopened.document, document);
        let reexported = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
        assert_eq!(reexported.bytes, first.bytes);

        for limits in [
            OdfExportLimits {
                max_table_rows: 3,
                ..OdfExportLimits::default()
            },
            OdfExportLimits {
                max_table_cells: 7,
                ..OdfExportLimits::default()
            },
            OdfExportLimits {
                max_table_columns: 2,
                ..OdfExportLimits::default()
            },
        ] {
            assert!(matches!(
                write_odt(&document, limits),
                Err(OdfError::LimitExceeded { .. })
            ));
        }
    }

    #[test]
    fn notes_are_deterministic_recursive_and_semantically_stable() {
        let source = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" office:version="1.4"><office:body><office:text><text:p>body<text:note text:id="source-footnote" text:note-class="footnote"><text:note-citation/><text:note-body><text:p>foot paragraph</text:p><table:table><table:table-row><table:table-cell><text:p>foot table</text:p></table:table-cell></table:table-row></table:table></text:note-body></text:note>middle<text:note text:id="source-endnote" text:note-class="endnote"><text:note-citation/><text:note-body><text:p>end paragraph</text:p></text:note-body></text:note>end</text:p></office:text></office:body></office:document-content>"#;
        let imported = import_content_xml(
            source.as_bytes(),
            OdfVersion::V1_4,
            OdfImportLimits::default(),
        )
        .unwrap();
        assert!(imported.report.entries.is_empty(), "{:?}", imported.report);
        let document = imported.document;

        let first = write_odt(&document, OdfExportLimits::default()).unwrap();
        let second = write_odt(&document, OdfExportLimits::default()).unwrap();
        assert_eq!(first.bytes, second.bytes);
        assert!(first.report.entries.is_empty(), "{:?}", first.report);

        let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
        let content =
            String::from_utf8(package.read_part(crate::docs::odf::CONTENT_PART).unwrap()).unwrap();
        assert_eq!(content.matches("<text:note ").count(), 2);
        assert!(content.contains("text:note-class=\"footnote\""));
        assert!(content.contains("text:note-class=\"endnote\""));
        assert!(content.contains("<text:note-citation/><text:note-body><text:p>foot"));
        assert!(content.contains("<table:table>"));

        let reopened = package.import_document(OdfImportLimits::default()).unwrap();
        assert!(reopened.report.entries.is_empty(), "{:?}", reopened.report);
        assert_eq!(reopened.document, document);
        let reexported = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
        assert_eq!(reexported.bytes, first.bytes);

        assert!(matches!(
            write_odt(
                &document,
                OdfExportLimits {
                    max_notes: 1,
                    ..OdfExportLimits::default()
                },
            ),
            Err(OdfError::LimitExceeded {
                limit: "odt_export_notes",
                observed: 2,
                allowed: 1,
            })
        ));
    }

    #[test]
    fn shared_and_unreferenced_notes_have_explicit_export_outcomes() {
        let source = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.4"><office:body><office:text><text:p>x<text:note text:id="n" text:note-class="footnote"><text:note-citation/><text:note-body><text:p>note</text:p></text:note-body></text:note></text:p></office:text></office:body></office:document-content>"#;
        let mut document = import_content_xml(source, OdfVersion::V1_4, OdfImportLimits::default())
            .unwrap()
            .document;
        let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
            panic!("paragraph")
        };
        let InlineNode::NoteReference(mut repeated) = paragraph.inlines[1].clone() else {
            panic!("note reference")
        };
        repeated.id = crate::docs::model::NodeId::new(u128::MAX).unwrap();
        paragraph.inlines.push(InlineNode::NoteReference(repeated));
        document.definitions_mut().footnotes.insert(
            NoteId::new(crate::docs::model::NodeId::new(u128::MAX - 1).unwrap()),
            Note { blocks: Vec::new() },
        );
        document.validate().unwrap();

        let exported = write_odt(&document, OdfExportLimits::default()).unwrap();
        assert!(exported.report.entries.iter().any(|entry| {
            entry.feature == "odt.export.shared_note_reference"
                && entry.model_outcome == ModelOutcome::Degraded
        }));
        assert!(exported.report.entries.iter().any(|entry| {
            entry.feature == "odt.export.unreferenced_note"
                && entry.model_outcome == ModelOutcome::Omitted
        }));
        let mut package = OdtPackage::open(&exported.bytes, OdfPackageLimits::default()).unwrap();
        let content =
            String::from_utf8(package.read_part(crate::docs::odf::CONTENT_PART).unwrap()).unwrap();
        assert_eq!(content.matches("<text:note ").count(), 2);
        assert!(content.contains("-2\" text:note-class=\"footnote\""));
        package
            .import_document(OdfImportLimits::default())
            .unwrap()
            .document
            .validate()
            .unwrap();
    }

    #[test]
    fn non_rectangular_vertical_merge_is_reported_and_content_is_kept() {
        let source = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" office:version="1.4"><office:body><office:text><table:table><table:table-row><table:table-cell table:number-rows-spanned="2"><text:p>top</text:p></table:table-cell></table:table-row><table:table-row><table:covered-table-cell/></table:table-row></table:table></office:text></office:body></office:document-content>"#;
        let mut document = import_content_xml(
            source.as_bytes(),
            OdfVersion::V1_4,
            OdfImportLimits::default(),
        )
        .unwrap()
        .document;
        let BlockNode::Table(table) = &mut document.body_mut()[0] else {
            panic!("table")
        };
        let BlockNode::Paragraph(paragraph) = &mut table.rows[1].cells[0].blocks[0] else {
            panic!("continuation paragraph")
        };
        paragraph.properties.alignment = Some(Alignment::Center);

        let exported = write_odt(&document, OdfExportLimits::default()).unwrap();
        assert!(exported.report.entries.iter().any(|entry| {
            entry.feature == "odt.export.table_merge"
                && entry.model_outcome == ModelOutcome::Degraded
        }));
        let mut package = OdtPackage::open(&exported.bytes, OdfPackageLimits::default()).unwrap();
        let content =
            String::from_utf8(package.read_part(crate::docs::odf::CONTENT_PART).unwrap()).unwrap();
        assert!(!content.contains("table:number-rows-spanned"));
        assert!(content.contains("<text:p text:style-name=\"P_center\"></text:p>"));
        let reopened = package.import_document(OdfImportLimits::default()).unwrap();
        let BlockNode::Table(table) = &reopened.document.body()[0] else {
            panic!("reopened table")
        };
        assert_eq!(table.rows[0].cells[0].properties.vertical_merge, None);
        assert_eq!(table.rows[1].cells[0].properties.vertical_merge, None);
        let BlockNode::Paragraph(paragraph) = &table.rows[1].cells[0].blocks[0] else {
            panic!("reopened paragraph")
        };
        assert_eq!(paragraph.properties.alignment, Some(Alignment::Center));
    }

    #[test]
    fn unsupported_list_labels_are_reported_and_projected_as_plain_paragraphs() {
        let mut document = core_document();
        let mut ids = crate::docs::model::IdGenerator::new(0x0d7);
        let abstract_id = crate::docs::model::v1::AbstractNumberingId::new(ids.next_id().unwrap());
        let instance_id = NumberingInstanceId::new(ids.next_id().unwrap());
        document.definitions_mut().abstract_numbering.insert(
            abstract_id,
            crate::docs::model::v1::AbstractNumbering {
                levels: vec![crate::docs::model::v1::NumberingLevel {
                    level: 0,
                    start: 1,
                    num_fmt: Some(NumberFormat::DecimalZero),
                    lvl_text: Some("%1".to_owned()),
                    lvl_jc: None,
                    suff: None,
                    is_lgl: false,
                    paragraph_properties: None,
                    run_properties: None,
                    style_ref: None,
                    pstyle: None,
                    lvl_restart: None,
                    template_code: None,
                    tentative: false,
                    picture_bullet: None,
                }],
                multi_level_type: None,
                num_style_link: None,
                style_link: None,
            },
        );
        document.definitions_mut().numbering.insert(
            instance_id,
            crate::docs::model::v1::NumberingInstance {
                abstract_ref: abstract_id,
                overrides: Vec::new(),
            },
        );
        let paragraph = match &mut document.body_mut()[0] {
            BlockNode::Paragraph(paragraph) => paragraph,
            _ => panic!("paragraph"),
        };
        paragraph.properties.numbering = Some(crate::docs::model::v1::NumberingRef {
            instance: instance_id,
            level: 0,
        });

        let exported = write_odt(&document, OdfExportLimits::default()).unwrap();
        for feature in ["odt.export.list_label", "odt.export.numbering"] {
            assert!(
                exported
                    .report
                    .entries
                    .iter()
                    .any(|entry| entry.feature == feature),
                "missing {feature}"
            );
        }
        let mut package = OdtPackage::open(&exported.bytes, OdfPackageLimits::default()).unwrap();
        let content =
            String::from_utf8(package.read_part(crate::docs::odf::CONTENT_PART).unwrap()).unwrap();
        assert!(!content.contains("<text:list"));
        assert!(content.contains("<text:p>one"));
    }

    #[test]
    fn extended_run_properties_round_trip_to_a_fixed_point() {
        let mut document = core_document();
        let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
            panic!("paragraph")
        };
        let InlineNode::Run(run) = &mut paragraph.inlines[0] else {
            panic!("run")
        };
        run.properties.font_ref = Some(FontRef::Named(FontName {
            name: "Times New Roman".to_owned(),
        }));
        run.properties.vertical_alignment = Some(VerticalAlignment::Superscript);
        run.properties.all_caps = Some(true);
        run.properties.small_caps = Some(true);

        let first = write_odt(&document, OdfExportLimits::default()).unwrap();
        let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
        let content =
            String::from_utf8(package.read_part(crate::docs::odf::CONTENT_PART).unwrap()).unwrap();
        assert!(content.contains("fo:font-family=\"Times New Roman\""));
        assert!(content.contains("style:text-position=\"super\""));
        assert!(content.contains("fo:text-transform=\"uppercase\""));
        assert!(content.contains("fo:font-variant=\"small-caps\""));
        assert!(
            !first
                .report
                .entries
                .iter()
                .any(|entry| entry.feature == "odt.export.run_properties")
        );

        let reopened = package.import_document(OdfImportLimits::default()).unwrap();
        reopened.document.validate().unwrap();
        let BlockNode::Paragraph(paragraph) = &reopened.document.body()[0] else {
            panic!("paragraph")
        };
        let InlineNode::Run(run) = &paragraph.inlines[0] else {
            panic!("run")
        };
        assert_eq!(
            run.properties.font_ref,
            Some(FontRef::Named(FontName {
                name: "Times New Roman".to_owned(),
            }))
        );
        assert_eq!(
            run.properties.vertical_alignment,
            Some(VerticalAlignment::Superscript)
        );
        assert_eq!(run.properties.all_caps, Some(true));
        assert_eq!(run.properties.small_caps, Some(true));

        let second = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
        assert_eq!(first.bytes, second.bytes);
    }

    #[test]
    fn font_family_with_control_char_round_trips_via_numeric_ref() {
        let mut document = core_document();
        let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
            panic!("paragraph")
        };
        let InlineNode::Run(run) = &mut paragraph.inlines[0] else {
            panic!("run")
        };
        run.properties.font_ref = Some(FontRef::Named(FontName {
            name: "Ar\tial".to_owned(),
        }));
        let first = write_odt(&document, OdfExportLimits::default()).unwrap();
        let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
        let content =
            String::from_utf8(package.read_part(crate::docs::odf::CONTENT_PART).unwrap()).unwrap();
        assert!(
            content.contains(r#"fo:font-family="Ar&#9;ial""#),
            "{content}"
        );
        let reopened = package.import_document(OdfImportLimits::default()).unwrap();
        let second = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
        assert_eq!(first.bytes, second.bytes);
    }

    #[test]
    fn padded_font_family_round_trips_without_trimming() {
        let mut document = core_document();
        let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
            panic!("paragraph")
        };
        let InlineNode::Run(run) = &mut paragraph.inlines[0] else {
            panic!("run")
        };
        run.properties.font_ref = Some(FontRef::Named(FontName {
            name: " Arial ".to_owned(),
        }));
        let first = write_odt(&document, OdfExportLimits::default()).unwrap();
        let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
        let reopened = package.import_document(OdfImportLimits::default()).unwrap();
        let BlockNode::Paragraph(paragraph) = &reopened.document.body()[0] else {
            panic!("paragraph")
        };
        let InlineNode::Run(run) = &paragraph.inlines[0] else {
            panic!("run")
        };
        assert_eq!(
            run.properties.font_ref,
            Some(FontRef::Named(FontName {
                name: " Arial ".to_owned(),
            }))
        );
        let second = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
        assert_eq!(first.bytes, second.bytes);
    }

    #[test]
    fn paragraph_properties_round_trip_to_a_fixed_point() {
        use crate::docs::model::v1::{Indentation, Spacing};
        let mut document = core_document();
        let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
            panic!("paragraph")
        };
        paragraph.properties.indentation = Some(Indentation {
            start_twips: Some(720),
            end_twips: Some(360),
            first_line_twips: Some(240),
            hanging_twips: None,
        });
        paragraph.properties.spacing = Some(Spacing {
            before_twips: Some(120),
            after_twips: Some(240),
            line_percent: Some(150),
            ..Spacing::default()
        });
        paragraph.properties.keep_next = Some(true);
        paragraph.properties.keep_lines = Some(true);
        paragraph.properties.page_break_before = Some(true);

        let first = write_odt(&document, OdfExportLimits::default()).unwrap();
        let mut package = OdtPackage::open(&first.bytes, OdfPackageLimits::default()).unwrap();
        let content =
            String::from_utf8(package.read_part(crate::docs::odf::CONTENT_PART).unwrap()).unwrap();
        for expected in [
            "fo:margin-left=\"36pt\"",
            "fo:margin-right=\"18pt\"",
            "fo:text-indent=\"12pt\"",
            "fo:margin-top=\"6pt\"",
            "fo:margin-bottom=\"12pt\"",
            "fo:line-height=\"150%\"",
            "fo:keep-with-next=\"always\"",
            "fo:keep-together=\"always\"",
            "fo:break-before=\"page\"",
        ] {
            assert!(
                content.contains(expected),
                "missing {expected} in {content}"
            );
        }
        assert!(
            !first
                .report
                .entries
                .iter()
                .any(|entry| entry.feature == "odt.export.paragraph_properties")
        );

        let reopened = package.import_document(OdfImportLimits::default()).unwrap();
        reopened.document.validate().unwrap();
        let BlockNode::Paragraph(paragraph) = &reopened.document.body()[0] else {
            panic!("paragraph")
        };
        assert_eq!(
            paragraph.properties.indentation,
            Some(Indentation {
                start_twips: Some(720),
                end_twips: Some(360),
                first_line_twips: Some(240),
                hanging_twips: None,
            })
        );
        assert_eq!(
            paragraph.properties.spacing,
            Some(Spacing {
                before_twips: Some(120),
                after_twips: Some(240),
                line_percent: Some(150),
                ..Spacing::default()
            })
        );
        assert_eq!(paragraph.properties.keep_next, Some(true));
        assert_eq!(paragraph.properties.keep_lines, Some(true));
        assert_eq!(paragraph.properties.page_break_before, Some(true));

        let second = write_odt(&reopened.document, OdfExportLimits::default()).unwrap();
        assert_eq!(first.bytes, second.bytes);
    }

    #[test]
    fn unsupported_formatting_is_reported_and_limits_fail_atomically() {
        let mut document = core_document();
        let BlockNode::Paragraph(paragraph) = &mut document.body_mut()[0] else {
            panic!("paragraph")
        };
        let InlineNode::Run(run) = &mut paragraph.inlines[0] else {
            panic!("run")
        };
        run.properties.bold = Some(true);
        run.properties.hidden = Some(true);
        let exported = write_odt(&document, OdfExportLimits::default()).unwrap();
        assert!(
            exported
                .report
                .entries
                .iter()
                .any(|entry| entry.feature == "odt.export.run_properties")
        );

        let error = write_odt(
            &document,
            OdfExportLimits {
                max_content_bytes: 8,
                ..OdfExportLimits::default()
            },
        )
        .unwrap_err();
        assert!(matches!(
            error,
            OdfError::LimitExceeded {
                limit: "odt_export_content_bytes",
                ..
            }
        ));
        let invalid = write_odt(
            &document,
            OdfExportLimits {
                max_blocks: usize::MAX,
                ..OdfExportLimits::default()
            },
        )
        .unwrap_err();
        assert!(matches!(
            invalid,
            OdfError::InvalidLimitConfiguration {
                limit: "odt_export_blocks",
                ..
            }
        ));
    }
}
