use serde::{Deserialize, Serialize};

use super::{
    BorderEdge, DashStyle, NumberingInstanceId, RevisionGroup, Rgba, SectionId, Shading, StyleId,
    TextDirection,
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropChange<P> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor_group: Option<RevisionGroup>,
    pub prior: Box<P>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkRevisionKind {
    Insertion,
    Deletion,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarkRevision {
    pub kind: MarkRevisionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParagraphBorders {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottom: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub between: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar: Option<BorderEdge>,
}

impl ParagraphBorders {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

static NO_PARAGRAPH_BORDERS: ParagraphBorders = ParagraphBorders {
    top: None,
    bottom: None,
    start: None,
    end: None,
    between: None,
    bar: None,
};

#[derive(Clone, Default)]
pub struct BoxedParagraphBorders(Option<Box<ParagraphBorders>>);

impl BoxedParagraphBorders {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.as_ref().is_none_or(|borders| borders.is_empty())
    }

    #[must_use]
    pub fn is_allocated(&self) -> bool {
        self.0.is_some()
    }
}

impl From<ParagraphBorders> for BoxedParagraphBorders {
    fn from(borders: ParagraphBorders) -> Self {
        if borders.is_empty() {
            Self(None)
        } else {
            Self(Some(Box::new(borders)))
        }
    }
}

impl std::ops::Deref for BoxedParagraphBorders {
    type Target = ParagraphBorders;

    fn deref(&self) -> &ParagraphBorders {
        self.0.as_deref().unwrap_or(&NO_PARAGRAPH_BORDERS)
    }
}

impl std::ops::DerefMut for BoxedParagraphBorders {
    fn deref_mut(&mut self) -> &mut ParagraphBorders {
        self.0.get_or_insert_with(Box::default)
    }
}

impl std::fmt::Debug for BoxedParagraphBorders {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&**self, f)
    }
}

impl PartialEq for BoxedParagraphBorders {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for BoxedParagraphBorders {}

impl Serialize for BoxedParagraphBorders {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (**self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for BoxedParagraphBorders {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        ParagraphBorders::deserialize(deserializer).map(Self::from)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TabAlignment {
    Start,
    Center,
    End,
    Decimal,
    Bar,
    Clear,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TabLeader {
    Dot,
    Hyphen,
    Underscore,
    MiddleDot,
    Heavy,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TabStop {
    pub position_twips: i32,
    pub alignment: TabAlignment,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader: Option<TabLeader>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    Start,
    End,
    Center,
    Justify,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VerticalTextAlignment {
    Auto,
    Baseline,
    Bottom,
    Center,
    Top,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StyleKind {
    Paragraph,
    Character,
    Table,
    Numbering,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakKind {
    Line,
    Page,
    Column,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeColorRef {
    Dark1,
    Light1,
    Dark2,
    Light2,
    Accent1,
    Accent2,
    Accent3,
    Accent4,
    Accent5,
    Accent6,
    Hyperlink,
    FollowedHyperlink,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeFontRef {
    MajorAscii,
    MajorHAnsi,
    MajorEastAsia,
    MajorBidi,
    MinorAscii,
    MinorHAnsi,
    MinorEastAsia,
    MinorBidi,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RunFontHint {
    Default,
    EastAsia,
    Cs,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeColor {
    pub slot: ThemeColorRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_tint: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_shade: Option<u8>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Color {
    Auto,
    Theme(ThemeColor),
    Rgb(RgbColor),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FontName {
    pub name: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeFont {
    pub slot: ThemeFontRef,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FontRef {
    Theme(ThemeFont),
    Named(FontName),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FontFamilyKind {
    Auto,
    Decorative,
    Modern,
    Roman,
    Script,
    Swiss,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FontPitch {
    Default,
    Fixed,
    Variable,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FontSig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb0: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb3: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csb0: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csb1: Option<String>,
}

impl FontSig {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.usb0.is_none()
            && self.usb1.is_none()
            && self.usb2.is_none()
            && self.usb3.is_none()
            && self.csb0.is_none()
            && self.csb1.is_none()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FontDescriptor {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panose1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<FontFamilyKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<FontPitch>,
    #[serde(default, skip_serializing_if = "FontSig::is_empty")]
    pub sig: FontSig,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_true_type: bool,
    #[serde(default, skip_serializing_if = "EmbeddedFontSet::is_empty")]
    pub embedded: EmbeddedFontSet,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EmbeddedFace {
    pub font_key: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub subsetted: bool,
    pub relationship_id: String,
    pub part_name: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EmbeddedFontSet {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regular: Option<EmbeddedFace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<EmbeddedFace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<EmbeddedFace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold_italic: Option<EmbeddedFace>,
}

impl EmbeddedFontSet {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.regular.is_none()
            && self.bold.is_none()
            && self.italic.is_none()
            && self.bold_italic.is_none()
    }

    #[must_use]
    pub fn faces(&self) -> Vec<(&'static str, &EmbeddedFace)> {
        [
            ("w:embedRegular", &self.regular),
            ("w:embedBold", &self.bold),
            ("w:embedItalic", &self.italic),
            ("w:embedBoldItalic", &self.bold_italic),
        ]
        .into_iter()
        .filter_map(|(name, face)| face.as_ref().map(|face| (name, face)))
        .collect()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum FontProgramFormat {
    TrueType,
    OpenTypeCff,
    BareCff,
}

#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
#[serde(rename_all = "camelCase")]
pub enum FontProgramStyle {
    #[default]
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

impl FontProgramStyle {
    #[must_use]
    pub const fn attributes(self) -> (bool, bool) {
        match self {
            Self::Regular => (false, false),
            Self::Bold => (true, false),
            Self::Italic => (false, true),
            Self::BoldItalic => (true, true),
        }
    }

    #[must_use]
    pub const fn embed_element(self) -> &'static str {
        match self {
            Self::Regular => "w:embedRegular",
            Self::Bold => "w:embedBold",
            Self::Italic => "w:embedItalic",
            Self::BoldItalic => "w:embedBoldItalic",
        }
    }

    fn is_regular(&self) -> bool {
        *self == Self::Regular
    }
}

pub const MAX_FONT_PROGRAMS: usize = 4096;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[non_exhaustive]
pub struct EmbeddedFontProgram {
    pub family: String,
    #[serde(default, skip_serializing_if = "FontProgramStyle::is_regular")]
    pub style: FontProgramStyle,
    pub format: FontProgramFormat,
    pub part_name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub subsetted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_name: Option<String>,
}

impl EmbeddedFontProgram {
    #[must_use]
    pub fn new(
        family: impl Into<String>,
        style: FontProgramStyle,
        format: FontProgramFormat,
        part_name: impl Into<String>,
    ) -> Self {
        Self {
            family: family.into(),
            style,
            format,
            part_name: part_name.into(),
            subsetted: false,
            source_name: None,
        }
    }

    #[must_use]
    pub fn with_subsetted(mut self, subsetted: bool) -> Self {
        self.subsetted = subsetted;
        self
    }

    #[must_use]
    pub fn with_source_name(mut self, source_name: impl Into<String>) -> Self {
        self.source_name = Some(source_name.into());
        self
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeFontEntry {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub typeface: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charset: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScriptFont {
    pub script: String,
    pub typeface: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FontCollection {
    #[serde(default, skip_serializing_if = "ThemeFontEntry::is_default")]
    pub latin: ThemeFontEntry,
    #[serde(default, skip_serializing_if = "ThemeFontEntry::is_default")]
    pub ea: ThemeFontEntry,
    #[serde(default, skip_serializing_if = "ThemeFontEntry::is_default")]
    pub cs: ThemeFontEntry,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub script_overrides: Vec<ScriptFont>,
}

impl ThemeFontEntry {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == ThemeFontEntry::default()
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FontScheme {
    pub major: FontCollection,
    pub minor: FontCollection,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemColor {
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_color: Option<RgbColor>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SchemeColor {
    Srgb(RgbColor),
    System(SystemColor),
}

impl Default for SchemeColor {
    fn default() -> Self {
        SchemeColor::Srgb(RgbColor::default())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum StyleColor {
    Placeholder,
    Fixed(Rgba),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FillStyle {
    pub color: StyleColor,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineStyle {
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub width_emu: i64,
    pub color: StyleColor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<DashStyle>,
}

fn is_zero_i64(value: &i64) -> bool {
    *value == 0
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatScheme {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fill_styles: Vec<Option<FillStyle>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line_styles: Vec<Option<LineStyle>>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeStyleRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_idx: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<Rgba>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_idx: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_color: Option<Rgba>,
}

pub const MAX_OBJECT_NAME_BYTES: usize = 1024;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObjectName {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner_title: Option<String>,
    #[serde(default, skip_serializing_if = "ObjectLocks::is_empty")]
    pub locks: ObjectLocks,
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LockFlags {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_grp: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_ungrp: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_drilldown: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_select: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_rot: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_change_aspect: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_move: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_resize: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_edit_points: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_adjust_handles: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_change_arrowheads: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_change_shape_type: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_text_edit: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_crop: bool,
}

impl LockFlags {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    #[must_use]
    pub fn attributes(&self) -> [(&'static str, bool); 14] {
        [
            ("noGrp", self.no_grp),
            ("noUngrp", self.no_ungrp),
            ("noDrilldown", self.no_drilldown),
            ("noSelect", self.no_select),
            ("noRot", self.no_rot),
            ("noChangeAspect", self.no_change_aspect),
            ("noMove", self.no_move),
            ("noResize", self.no_resize),
            ("noEditPoints", self.no_edit_points),
            ("noAdjustHandles", self.no_adjust_handles),
            ("noChangeArrowheads", self.no_change_arrowheads),
            ("noChangeShapeType", self.no_change_shape_type),
            ("noTextEdit", self.no_text_edit),
            ("noCrop", self.no_crop),
        ]
    }

    pub fn flag_mut(&mut self, attribute: &[u8]) -> Option<&mut bool> {
        Some(match attribute {
            b"noGrp" => &mut self.no_grp,
            b"noUngrp" => &mut self.no_ungrp,
            b"noDrilldown" => &mut self.no_drilldown,
            b"noSelect" => &mut self.no_select,
            b"noRot" => &mut self.no_rot,
            b"noChangeAspect" => &mut self.no_change_aspect,
            b"noMove" => &mut self.no_move,
            b"noResize" => &mut self.no_resize,
            b"noEditPoints" => &mut self.no_edit_points,
            b"noAdjustHandles" => &mut self.no_adjust_handles,
            b"noChangeArrowheads" => &mut self.no_change_arrowheads,
            b"noChangeShapeType" => &mut self.no_change_shape_type,
            b"noTextEdit" => &mut self.no_text_edit,
            b"noCrop" => &mut self.no_crop,
            _ => return None,
        })
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        let mut merged = self;
        for (name, on) in other.attributes() {
            if on && let Some(flag) = merged.flag_mut(name.as_bytes()) {
                *flag = true;
            }
        }
        merged
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LockElement {
    Frame,
    Picture,
    Shape,
    Group,
}

impl LockElement {
    #[must_use]
    pub fn from_local_name(local: &[u8]) -> Option<Self> {
        match local {
            b"graphicFrameLocks" => Some(Self::Frame),
            b"picLocks" => Some(Self::Picture),
            b"spLocks" => Some(Self::Shape),
            b"grpSpLocks" => Some(Self::Group),
            _ => None,
        }
    }

    #[must_use]
    pub const fn qualified_name(self) -> &'static str {
        match self {
            Self::Frame => "a:graphicFrameLocks",
            Self::Picture => "a:picLocks",
            Self::Shape => "a:spLocks",
            Self::Group => "a:grpSpLocks",
        }
    }

    #[must_use]
    pub fn carries(self, attribute: &[u8]) -> bool {
        let common = matches!(
            attribute,
            b"noGrp" | b"noSelect" | b"noChangeAspect" | b"noMove" | b"noResize"
        );
        let shape_like = matches!(
            attribute,
            b"noRot"
                | b"noEditPoints"
                | b"noAdjustHandles"
                | b"noChangeArrowheads"
                | b"noChangeShapeType"
        );
        common
            || match self {
                Self::Frame => attribute == b"noDrilldown",
                Self::Picture => shape_like || attribute == b"noCrop",
                Self::Shape => shape_like || attribute == b"noTextEdit",
                Self::Group => matches!(attribute, b"noUngrp" | b"noRot"),
            }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObjectLocks {
    #[serde(default, skip_serializing_if = "LockFlags::is_empty")]
    pub frame: LockFlags,
    #[serde(default, skip_serializing_if = "LockFlags::is_empty")]
    pub object: LockFlags,
}

impl ObjectLocks {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frame.is_empty() && self.object.is_empty()
    }

    #[must_use]
    pub const fn locks_aspect_ratio(&self) -> bool {
        self.frame.no_change_aspect || self.object.no_change_aspect
    }
}

impl ObjectName {
    pub const GENERIC_PICTURE: &'static str = "Picture 1";
    pub const GENERIC_GROUP: &'static str = "Group 1";
    pub const GENERIC_OBJECT: &'static str = "Object 1";
    pub const GENERIC_TEXT_BOX: &'static str = "Text Box 1";
    pub const GENERIC_SHAPE: &'static str = "Shape";
    pub const GENERIC_CHILD_TEXT_BOX: &'static str = "Text Box";
    pub const GENERIC_CHILD_GROUP: &'static str = "Group";

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.title.is_none()
            && self.inner_name.is_none()
            && self.inner_title.is_none()
            && self.locks.is_empty()
    }

    #[must_use]
    pub fn without_generic(mut self, generic: &str) -> Self {
        if self.name.as_deref() == Some(generic) {
            self.name = None;
        }
        self
    }
}

impl FormatScheme {
    #[must_use]
    pub fn fill_style(&self, idx: u32) -> Option<FillStyle> {
        Self::entry(&self.fill_styles, idx)
    }

    #[must_use]
    pub fn line_style(&self, idx: u32) -> Option<LineStyle> {
        Self::entry(&self.line_styles, idx)
    }

    fn entry<T: Copy>(list: &[Option<T>], idx: u32) -> Option<T> {
        if idx == 0 || idx >= 1000 {
            return None;
        }
        list.get(usize::try_from(idx).ok()? - 1).copied().flatten()
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ColorScheme {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub dark1: SchemeColor,
    pub light1: SchemeColor,
    pub dark2: SchemeColor,
    pub light2: SchemeColor,
    pub accent1: SchemeColor,
    pub accent2: SchemeColor,
    pub accent3: SchemeColor,
    pub accent4: SchemeColor,
    pub accent5: SchemeColor,
    pub accent6: SchemeColor,
    pub hyperlink: SchemeColor,
    pub followed_hyperlink: SchemeColor,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Indentation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_line_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hanging_twips: Option<i32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineRule {
    Auto,
    AtLeast,
    Exact,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spacing {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_percent: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_rule: Option<LineRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_twips: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_auto: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_auto: Option<bool>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NumberingRef {
    pub instance: NumberingInstanceId,
    pub level: u8,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DropCapMode {
    Drop,
    Margin,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameWrap {
    Around,
    NotBeside,
    Auto,
    None,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameHorizontalAnchor {
    Margin,
    Page,
    Text,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameVerticalAnchor {
    Margin,
    Page,
    Text,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameHorizontalAlignment {
    Center,
    Inside,
    Left,
    Outside,
    Right,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameVerticalAlignment {
    Bottom,
    Center,
    Inline,
    Inside,
    Outside,
    Top,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DropCapFrame {
    pub mode: DropCapMode,
    pub lines: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrap: Option<FrameWrap>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_anchor: Option<FrameHorizontalAnchor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_anchor: Option<FrameVerticalAnchor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_alignment: Option<FrameHorizontalAlignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_alignment: Option<FrameVerticalAlignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_position_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_position_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_space_twips: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_space_twips: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParagraphProperties {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_ref: Option<StyleId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbering: Option<NumberingRef>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub numbering_none: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alignment: Option<Alignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indentation: Option<Indentation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spacing: Option<Spacing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drop_cap_frame: Option<DropCapFrame>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_next: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_lines: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_break_before: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widow_control: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contextual_spacing: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suppress_line_numbers: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline_level: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collapsed: Option<bool>,
    #[serde(default, skip_serializing_if = "BoxedParagraphBorders::is_empty")]
    pub borders: BoxedParagraphBorders,
    #[serde(default, skip_serializing_if = "Shading::is_empty")]
    pub shading: Shading,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<TabStop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_break: Option<SectionId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bidi: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_wrap: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kinsoku: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snap_to_grid: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mirror_indents: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adjust_right_ind: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suppress_auto_hyphens: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overflow_punct: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_line_punct: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_space_de: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_space_dn: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_alignment: Option<VerticalTextAlignment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_direction: Option<TextDirection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark_run: Option<Box<RunProperties>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prop_change: Option<Box<PropChange<ParagraphProperties>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark_revision: Option<Box<MarkRevision>>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerticalAlignment {
    Baseline,
    Superscript,
    Subscript,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightColor {
    None,
    Black,
    Blue,
    Cyan,
    DarkBlue,
    DarkCyan,
    DarkGray,
    DarkGreen,
    DarkMagenta,
    DarkRed,
    DarkYellow,
    Green,
    LightGray,
    Magenta,
    Red,
    White,
    Yellow,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EmphasisMark {
    None,
    Dot,
    Comma,
    Circle,
    UnderDot,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UnderlineStyle {
    #[default]
    Single,
    Double,
    Thick,
    Dotted,
    Dashed,
    DotDash,
    Wavy,
    Words,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunProperties {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_ref: Option<StyleId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold_complex: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic_complex: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline_color: Option<RgbColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline_style: Option<UnderlineStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strike: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_half_points: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_complex_half_points: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_ref: Option<FontRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_ref_h_ansi: Option<FontRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_ref_cs: Option<FontRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_ref_east_asia: Option<FontRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_hint: Option<RunFontHint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all_caps: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub small_caps: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web_hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_proof: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub double_strike: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_alignment: Option<VerticalAlignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlight: Option<HighlightColor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emphasis: Option<EmphasisMark>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character_spacing_twips: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character_scale_percent: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kerning_half_points: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ligatures: Option<Ligatures>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_half_points: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emboss: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imprint: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtl: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snap_to_grid: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spec_vanish: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_text_fill: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<BorderEdge>,
    #[serde(default, skip_serializing_if = "Shading::is_empty")]
    pub shading: Shading,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prop_change: Option<Box<PropChange<RunProperties>>>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Language {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub east_asia: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bidi: Option<String>,
}

impl Language {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, Hash)]
#[serde(rename_all = "camelCase")]
#[repr(u8)]
pub enum Ligatures {
    None = 0,
    Standard = 1,
    Contextual = 2,
    StandardContextual = 3,
    Historical = 4,
    StandardHistorical = 5,
    ContextualHistorical = 6,
    StandardContextualHistorical = 7,
    Discretional = 8,
    StandardDiscretional = 9,
    ContextualDiscretional = 10,
    StandardContextualDiscretional = 11,
    HistoricalDiscretional = 12,
    StandardHistoricalDiscretional = 13,
    ContextualHistoricalDiscretional = 14,
    All = 15,
}
impl Ligatures {
    pub fn from_ooxml_token(token: &str) -> Option<Self> {
        match token {
            "none" => Some(Self::None),
            "standard" => Some(Self::Standard),
            "contextual" => Some(Self::Contextual),
            "standardContextual" => Some(Self::StandardContextual),
            "historical" => Some(Self::Historical),
            "standardHistorical" => Some(Self::StandardHistorical),
            "contextualHistorical" => Some(Self::ContextualHistorical),
            "standardContextualHistorical" => Some(Self::StandardContextualHistorical),
            "discretional" => Some(Self::Discretional),
            "standardDiscretional" => Some(Self::StandardDiscretional),
            "contextualDiscretional" => Some(Self::ContextualDiscretional),
            "standardContextualDiscretional" => Some(Self::StandardContextualDiscretional),
            "historicalDiscretional" => Some(Self::HistoricalDiscretional),
            "standardHistoricalDiscretional" => Some(Self::StandardHistoricalDiscretional),
            "contextualHistoricalDiscretional" => Some(Self::ContextualHistoricalDiscretional),
            "all" => Some(Self::All),
            _ => None,
        }
    }
    pub fn ooxml_token(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Standard => "standard",
            Self::Contextual => "contextual",
            Self::StandardContextual => "standardContextual",
            Self::Historical => "historical",
            Self::StandardHistorical => "standardHistorical",
            Self::ContextualHistorical => "contextualHistorical",
            Self::StandardContextualHistorical => "standardContextualHistorical",
            Self::Discretional => "discretional",
            Self::StandardDiscretional => "standardDiscretional",
            Self::ContextualDiscretional => "contextualDiscretional",
            Self::StandardContextualDiscretional => "standardContextualDiscretional",
            Self::HistoricalDiscretional => "historicalDiscretional",
            Self::StandardHistoricalDiscretional => "standardHistoricalDiscretional",
            Self::ContextualHistoricalDiscretional => "contextualHistoricalDiscretional",
            Self::All => "all",
        }
    }
    pub const fn bits(self) -> u8 {
        self as u8
    }
}
