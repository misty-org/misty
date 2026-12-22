//! Themes as the file holds them: colour, font and format schemes, object
//! defaults, extra schemes, custom colours, colour maps and overrides.
//!
//! Absent stays absent, schema-required items included, because a hostile or
//! damaged part may lack them. A format scheme's fills, lines and effects, and an
//! object default's `spPr`, are the types their own areas use for a shape.

use crate::color::{Color, xml_enum};
use crate::d3::{Scene3D, Shape3D};
use crate::drawing::ShapeProperties;
use crate::effect::EffectProperties;
use crate::fill::Fill;
use crate::line::Line;
use crate::text::{BodyProperties, TextListStyle};

xml_enum! {
    /// `ST_ColorSchemeIndex`: the twelve slots of a colour scheme.
    ColorSchemeIndex {
        Dk1 = "dk1", Lt1 = "lt1", Dk2 = "dk2", Lt2 = "lt2",
        Accent1 = "accent1", Accent2 = "accent2", Accent3 = "accent3",
        Accent4 = "accent4", Accent5 = "accent5", Accent6 = "accent6",
        Hlink = "hlink", FolHlink = "folHlink",
    }
}

xml_enum! {
    /// The attributes of `CT_ColorMapping`: what a slide calls a colour.
    ColorMapSlot {
        Bg1 = "bg1", Tx1 = "tx1", Bg2 = "bg2", Tx2 = "tx2",
        Accent1 = "accent1", Accent2 = "accent2", Accent3 = "accent3",
        Accent4 = "accent4", Accent5 = "accent5", Accent6 = "accent6",
        Hlink = "hlink", FolHlink = "folHlink",
    }
}

xml_enum! {
    /// `ST_FontCollectionIndex`.
    FontCollectionIndex { Major = "major", Minor = "minor", None = "none" }
}

xml_enum! {
    /// `ST_OnOffStyleType`.
    OnOffStyle { On = "on", Off = "off", Def = "def" }
}

/// `CT_ColorScheme`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorScheme {
    /// `@name`.
    pub name: Option<String>,
    /// By [`ColorSchemeIndex`].
    pub slots: [Option<Color>; 12],
    /// `extLst`, by `uri`; the content stays in the part.
    pub extensions: Vec<String>,
}

impl ColorScheme {
    /// A slot's colour.
    pub fn get(&self, index: ColorSchemeIndex) -> Option<&Color> {
        self.slots[index as usize].as_ref()
    }
}

/// `CT_ColorMapping`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorMap {
    /// By [`ColorMapSlot`].
    // spec-audit: a:CT_ColorMapping/@bg1
    // spec-audit: a:CT_ColorMapping/@tx1
    // spec-audit: a:CT_ColorMapping/@bg2
    // spec-audit: a:CT_ColorMapping/@tx2
    // spec-audit: a:CT_ColorMapping/@accent1
    // spec-audit: a:CT_ColorMapping/@accent2
    // spec-audit: a:CT_ColorMapping/@accent3
    // spec-audit: a:CT_ColorMapping/@accent4
    // spec-audit: a:CT_ColorMapping/@accent5
    // spec-audit: a:CT_ColorMapping/@accent6
    // spec-audit: a:CT_ColorMapping/@hlink
    // spec-audit: a:CT_ColorMapping/@folHlink
    pub slots: [Option<ColorSchemeIndex>; 12],
    /// `extLst`, by `uri`; the content stays in the part.
    pub extensions: Vec<String>,
}

impl ColorMap {
    /// Where a slot points.
    pub fn get(&self, slot: ColorMapSlot) -> Option<ColorSchemeIndex> {
        self.slots[slot as usize]
    }
}

/// `CT_ColorMappingOverride`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColorMapOverride {
    /// `masterClrMapping`.
    Master,
    /// `overrideClrMapping`.
    Override(ColorMap),
}

/// `CT_TextFont`, as a theme font scheme uses it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextFont {
    /// `@typeface`. An empty string is meaningful: no font for this script.
    pub typeface: Option<String>,
    /// `@panose`, ten bytes as hex text.
    pub panose: Option<String>,
    /// `@pitchFamily`.
    pub pitch_family: Option<i8>,
    /// `@charset`.
    pub charset: Option<i8>,
}

/// `CT_SupplementalFont`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SupplementalFont {
    /// `@script`.
    pub script: Option<String>,
    /// `@typeface`.
    pub typeface: Option<String>,
}

/// `CT_FontCollection`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontCollection {
    /// `latin`.
    pub latin: Option<TextFont>,
    /// `ea`.
    pub ea: Option<TextFont>,
    /// `cs`.
    pub cs: Option<TextFont>,
    /// `font`, in order.
    pub fonts: Vec<SupplementalFont>,
    /// `extLst`, by `uri`; the content stays in the part.
    pub extensions: Vec<String>,
}

/// `CT_FontScheme`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontScheme {
    /// `@name`.
    pub name: Option<String>,
    /// `majorFont`.
    pub major: Option<FontCollection>,
    /// `minorFont`.
    pub minor: Option<FontCollection>,
    /// `extLst`, by `uri`; the content stays in the part.
    pub extensions: Vec<String>,
}

/// `CT_EffectStyleItem`, one entry of `effectStyleLst`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleEffect {
    /// `effectLst` or `effectDag`.
    pub effects: Option<EffectProperties>,
    /// `scene3d`.
    pub scene3d: Option<Box<Scene3D>>,
    /// `sp3d`.
    pub sp3d: Option<Box<Shape3D>>,
}

/// `CT_StyleMatrix`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormatScheme {
    /// `@name`.
    pub name: Option<String>,
    /// `fillStyleLst`.
    pub fills: Option<Vec<Fill>>,
    /// `lnStyleLst`.
    pub lines: Option<Vec<Line>>,
    /// `effectStyleLst`.
    pub effects: Option<Vec<StyleEffect>>,
    /// `bgFillStyleLst`.
    pub background_fills: Option<Vec<Fill>>,
}

impl FormatScheme {
    /// A style matrix fill reference: 1 to 999 is `fillStyleLst`, 1001 and up is
    /// `bgFillStyleLst`, and 0 or 1000 is no fill. `None` also for an index past
    /// the end of its list.
    pub fn fill(&self, idx: u32) -> Option<&Fill> {
        let (list, at) = match idx {
            0 | 1000 => return None,
            1..=999 => (&self.fills, idx - 1),
            _ => (&self.background_fills, idx - 1001),
        };
        list.as_ref()?.get(at as usize)
    }

    /// A style matrix line reference, 1-based; 0 is no line.
    pub fn line(&self, idx: u32) -> Option<&Line> {
        self.lines.as_ref()?.get(idx.checked_sub(1)? as usize)
    }

    /// A style matrix effect reference, 1-based; 0 is no effect.
    pub fn effect(&self, idx: u32) -> Option<&StyleEffect> {
        self.effects.as_ref()?.get(idx.checked_sub(1)? as usize)
    }
}

/// `CT_BaseStyles`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BaseStyles {
    /// `clrScheme`.
    pub color_scheme: Option<ColorScheme>,
    /// `fontScheme`.
    pub font_scheme: Option<FontScheme>,
    /// `fmtScheme`.
    pub format_scheme: Option<FormatScheme>,
    /// `extLst`, by `uri`; the content stays in the part.
    pub extensions: Vec<String>,
}

/// `CT_StyleMatrixReference`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleMatrixRef {
    /// `@idx`.
    pub idx: Option<u32>,
    /// The colour standing for `phClr`.
    pub color: Option<Color>,
}

/// `CT_FontReference`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontRef {
    /// `@idx`.
    pub idx: Option<FontCollectionIndex>,
    /// The colour.
    pub color: Option<Color>,
}

/// `CT_ShapeStyle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeStyle {
    /// `lnRef`.
    pub line: Option<StyleMatrixRef>,
    /// `fillRef`.
    pub fill: Option<StyleMatrixRef>,
    /// `effectRef`.
    pub effect: Option<StyleMatrixRef>,
    /// `fontRef`.
    pub font: Option<FontRef>,
}

/// `EG_ThemeableFontStyles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeableFont {
    /// `font`.
    Inline(FontCollection),
    /// `fontRef`.
    Ref(FontRef),
}

/// `CT_DefaultShapeDefinition`. `bodyPr` and `lstStyle` take part in a shape's text
/// inheritance (`MS-OI29500` 2.1.1379, 2.1.1388, 2.1.1399).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeDefinition {
    /// `spPr`. `xfrm` and `@bwMode` stay in the part, and are reported.
    pub shape_properties: Option<ShapeProperties>,
    /// `bodyPr`.
    pub body_properties: Option<BodyProperties>,
    /// `lstStyle`.
    pub list_style: Option<TextListStyle>,
    /// `style`.
    pub style: Option<ShapeStyle>,
    /// `extLst`, by `uri`; the content stays in the part.
    pub extensions: Vec<String>,
}

/// `CT_ObjectStyleDefaults`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectDefaults {
    /// `spDef`.
    pub shape: Option<ShapeDefinition>,
    /// `lnDef`.
    pub line: Option<ShapeDefinition>,
    /// `txDef`.
    pub text: Option<ShapeDefinition>,
    /// `extLst`, by `uri`; the content stays in the part.
    pub extensions: Vec<String>,
}

/// `CT_ColorSchemeAndMapping`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtraColorScheme {
    /// `clrScheme`.
    pub color_scheme: Option<ColorScheme>,
    /// `clrMap`.
    pub map: Option<ColorMap>,
}

/// `CT_CustomColor`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomColor {
    /// `@name`.
    pub name: Option<String>,
    /// The colour.
    pub color: Option<Color>,
}

/// `CT_ThemeFamily`, the Office 2013 extension.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThemeFamily {
    /// `@name`.
    pub name: Option<String>,
    /// `@id`.
    pub id: Option<String>,
    /// `@vid`.
    pub vid: Option<String>,
}

/// `CT_OfficeStyleSheet`: a theme part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Theme {
    /// `@name`.
    pub name: Option<String>,
    /// `themeElements`.
    pub elements: Option<BaseStyles>,
    /// `objectDefaults`.
    pub object_defaults: Option<ObjectDefaults>,
    /// `extraClrSchemeLst`.
    // spec-audit: a:CT_ColorSchemeList/extraClrScheme
    pub extra_color_schemes: Option<Vec<ExtraColorScheme>>,
    /// `custClrLst`.
    // spec-audit: a:CT_CustomColorList/custClr
    pub custom_colors: Option<Vec<CustomColor>>,
    /// `extLst`, by `uri`; the content stays in the part.
    pub extensions: Vec<String>,
    /// The `themeFamily` extension, where present.
    pub family: Option<ThemeFamily>,
}
