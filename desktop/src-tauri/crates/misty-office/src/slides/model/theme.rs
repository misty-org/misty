use crate::slides::model::color::{Color, xml_enum};
use crate::slides::model::d3::{Scene3D, Shape3D};
use crate::slides::model::drawing::ShapeProperties;
use crate::slides::model::effect::EffectProperties;
use crate::slides::model::fill::Fill;
use crate::slides::model::line::Line;
use crate::slides::model::text::{BodyProperties, TextListStyle};

xml_enum! {
    ColorSchemeIndex {
        Dk1 = "dk1", Lt1 = "lt1", Dk2 = "dk2", Lt2 = "lt2",
        Accent1 = "accent1", Accent2 = "accent2", Accent3 = "accent3",
        Accent4 = "accent4", Accent5 = "accent5", Accent6 = "accent6",
        Hlink = "hlink", FolHlink = "folHlink",
    }
}

xml_enum! {
    ColorMapSlot {
        Bg1 = "bg1", Tx1 = "tx1", Bg2 = "bg2", Tx2 = "tx2",
        Accent1 = "accent1", Accent2 = "accent2", Accent3 = "accent3",
        Accent4 = "accent4", Accent5 = "accent5", Accent6 = "accent6",
        Hlink = "hlink", FolHlink = "folHlink",
    }
}

xml_enum! {
    FontCollectionIndex { Major = "major", Minor = "minor", None = "none" }
}

xml_enum! {
    OnOffStyle { On = "on", Off = "off", Def = "def" }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorScheme {
    pub name: Option<String>,
    pub slots: [Option<Color>; 12],
    pub extensions: Vec<String>,
}

impl ColorScheme {
    pub fn get(&self, index: ColorSchemeIndex) -> Option<&Color> {
        self.slots[index as usize].as_ref()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorMap {
    pub slots: [Option<ColorSchemeIndex>; 12],
    pub extensions: Vec<String>,
}

impl ColorMap {
    pub fn get(&self, slot: ColorMapSlot) -> Option<ColorSchemeIndex> {
        self.slots[slot as usize]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColorMapOverride {
    Master,
    Override(ColorMap),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextFont {
    pub typeface: Option<String>,
    pub panose: Option<String>,
    pub pitch_family: Option<i8>,
    pub charset: Option<i8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SupplementalFont {
    pub script: Option<String>,
    pub typeface: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontCollection {
    pub latin: Option<TextFont>,
    pub ea: Option<TextFont>,
    pub cs: Option<TextFont>,
    pub fonts: Vec<SupplementalFont>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontScheme {
    pub name: Option<String>,
    pub major: Option<FontCollection>,
    pub minor: Option<FontCollection>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleEffect {
    pub effects: Option<EffectProperties>,
    pub scene3d: Option<Box<Scene3D>>,
    pub sp3d: Option<Box<Shape3D>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormatScheme {
    pub name: Option<String>,
    pub fills: Option<Vec<Fill>>,
    pub lines: Option<Vec<Line>>,
    pub effects: Option<Vec<StyleEffect>>,
    pub background_fills: Option<Vec<Fill>>,
}

impl FormatScheme {
    pub fn fill(&self, idx: u32) -> Option<&Fill> {
        let (list, at) = match idx {
            0 | 1000 => return None,
            1..=999 => (&self.fills, idx - 1),
            _ => (&self.background_fills, idx - 1001),
        };
        list.as_ref()?.get(at as usize)
    }

    pub fn line(&self, idx: u32) -> Option<&Line> {
        self.lines.as_ref()?.get(idx.checked_sub(1)? as usize)
    }

    pub fn effect(&self, idx: u32) -> Option<&StyleEffect> {
        self.effects.as_ref()?.get(idx.checked_sub(1)? as usize)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BaseStyles {
    pub color_scheme: Option<ColorScheme>,
    pub font_scheme: Option<FontScheme>,
    pub format_scheme: Option<FormatScheme>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleMatrixRef {
    pub idx: Option<u32>,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontRef {
    pub idx: Option<FontCollectionIndex>,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeStyle {
    pub line: Option<StyleMatrixRef>,
    pub fill: Option<StyleMatrixRef>,
    pub effect: Option<StyleMatrixRef>,
    pub font: Option<FontRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeableFont {
    Inline(FontCollection),
    Ref(FontRef),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeDefinition {
    pub shape_properties: Option<ShapeProperties>,
    pub body_properties: Option<BodyProperties>,
    pub list_style: Option<TextListStyle>,
    pub style: Option<ShapeStyle>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectDefaults {
    pub shape: Option<ShapeDefinition>,
    pub line: Option<ShapeDefinition>,
    pub text: Option<ShapeDefinition>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtraColorScheme {
    pub color_scheme: Option<ColorScheme>,
    pub map: Option<ColorMap>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomColor {
    pub name: Option<String>,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThemeFamily {
    pub name: Option<String>,
    pub id: Option<String>,
    pub vid: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Theme {
    pub name: Option<String>,
    pub elements: Option<BaseStyles>,
    pub object_defaults: Option<ObjectDefaults>,
    pub extra_color_schemes: Option<Vec<ExtraColorScheme>>,
    pub custom_colors: Option<Vec<CustomColor>>,
    pub extensions: Vec<String>,
    pub family: Option<ThemeFamily>,
}
