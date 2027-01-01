use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::sheets::model::ids::StyleId;

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BorderEdge {
    pub style: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Borders {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<BorderEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<BorderEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<BorderEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<BorderEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagonal: Option<BorderEdge>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub diagonal_up: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub diagonal_down: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside_horizontal: Option<BorderEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside_vertical: Option<BorderEdge>,
}

impl Borders {
    pub fn is_empty(&self) -> bool {
        self.left.is_none()
            && self.right.is_none()
            && self.top.is_none()
            && self.bottom.is_none()
            && self.diagonal.is_none()
            && self.inside_horizontal.is_none()
            && self.inside_vertical.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HAlign {
    Left,
    Center,
    Right,
    Fill,
    Justify,
    CenterContinuous,
    Distributed,
}

impl HAlign {
    pub fn ooxml(self) -> &'static str {
        match self {
            HAlign::Left => "left",
            HAlign::Center => "center",
            HAlign::Right => "right",
            HAlign::Fill => "fill",
            HAlign::Justify => "justify",
            HAlign::CenterContinuous => "centerContinuous",
            HAlign::Distributed => "distributed",
        }
    }

    pub fn from_ooxml(token: &str) -> Option<Self> {
        match token {
            "left" => Some(HAlign::Left),
            "center" => Some(HAlign::Center),
            "right" => Some(HAlign::Right),
            "fill" => Some(HAlign::Fill),
            "justify" => Some(HAlign::Justify),
            "centerContinuous" => Some(HAlign::CenterContinuous),
            "distributed" => Some(HAlign::Distributed),
            _ => None,
        }
    }

    pub fn base_edge(self) -> Self {
        match self {
            HAlign::Center | HAlign::CenterContinuous => HAlign::Center,
            HAlign::Right => HAlign::Right,
            _ => HAlign::Left,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VAlign {
    Top,
    Middle,
    Bottom,
    Justify,
    Distributed,
}

impl VAlign {
    pub fn ooxml(self) -> &'static str {
        match self {
            VAlign::Top => "top",
            VAlign::Middle => "center",
            VAlign::Bottom => "bottom",
            VAlign::Justify => "justify",
            VAlign::Distributed => "distributed",
        }
    }

    pub fn from_ooxml(token: &str) -> Option<Self> {
        match token {
            "top" => Some(VAlign::Top),
            "center" => Some(VAlign::Middle),
            "bottom" => Some(VAlign::Bottom),
            "justify" => Some(VAlign::Justify),
            "distributed" => Some(VAlign::Distributed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeTint {
    pub slot: u32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub tint_micro: i32,
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

impl ThemeTint {
    #[must_use]
    pub fn from_tint(slot: u32, tint: f64) -> Self {
        let clamped = if tint.is_finite() {
            tint.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        Self {
            slot,
            tint_micro: (clamped * 1_000_000.0).round() as i32,
        }
    }

    #[must_use]
    pub fn tint(&self) -> f64 {
        f64::from(self.tint_micro) / 1_000_000.0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Style {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_format: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<Underline>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vert_align: Option<VertAlign>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_scheme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_charset: Option<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub font_outline: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub font_shadow: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub font_condense: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub font_extend: bool,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size_hp: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_theme: Option<ThemeTint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_theme: Option<ThemeTint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_pattern: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_bg_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_bg_theme: Option<ThemeTint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_gradient: Option<GradientFill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<HAlign>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valign: Option<VAlign>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub shrink_to_fit: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading_order: Option<u8>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub justify_last_line: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_indent: Option<i16>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub wrap: bool,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub rotation: u16,
    #[serde(default, skip_serializing_if = "is_false")]
    pub clip: bool,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub indent: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<Borders>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula_hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub quote_prefix: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_ref: Option<u32>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero_u16(value: &u16) -> bool {
    *value == 0
}

fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

impl Style {
    pub fn set_font_color(&mut self, rgb: Option<String>, theme: Option<ThemeTint>) {
        self.font_color = rgb;
        self.font_theme = self.font_color.as_ref().and(theme);
    }

    pub fn set_fill_color(&mut self, rgb: Option<String>, theme: Option<ThemeTint>) {
        self.fill_color = rgb;
        self.fill_theme = self.fill_color.as_ref().and(theme);
    }

    pub fn is_default(&self) -> bool {
        self.number_format.is_none()
            && !self.bold
            && !self.italic
            && self.underline.is_none()
            && !self.strike
            && self.vert_align.is_none()
            && self.font_family.is_none()
            && self.font_scheme.is_none()
            && self.font_charset.is_none()
            && !self.font_outline
            && !self.font_shadow
            && !self.font_condense
            && !self.font_extend
            && self.font_name.is_none()
            && self.font_size_hp.is_none()
            && self.font_color.is_none()
            && self.font_theme.is_none()
            && self.fill_color.is_none()
            && self.fill_theme.is_none()
            && self.fill_pattern.is_none()
            && self.fill_bg_color.is_none()
            && self.fill_bg_theme.is_none()
            && self.fill_gradient.is_none()
            && self.align.is_none()
            && self.valign.is_none()
            && !self.wrap
            && !self.shrink_to_fit
            && self.reading_order.is_none()
            && !self.justify_last_line
            && self.relative_indent.is_none()
            && !self.clip
            && self.rotation == 0
            && self.indent == 0
            && self.border.is_none()
            && self.style_ref.is_none()
            && self.locked.is_none()
            && self.formula_hidden.is_none()
            && !self.quote_prefix
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<Style>", into = "Vec<Style>")]
pub struct StyleTable {
    entries: Vec<Style>,
    index: HashMap<Style, u32>,
}

impl StyleTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn intern(&mut self, style: Style) -> StyleId {
        if let Some(&index) = self.index.get(&style) {
            return Self::id_for(index);
        }
        let index = self.entries.len() as u32;
        self.entries.push(style.clone());
        self.index.insert(style, index);
        Self::id_for(index)
    }

    pub fn get(&self, id: StyleId) -> Option<&Style> {
        let index = self.index_of(id)? as usize;
        self.entries.get(index)
    }

    pub fn index_of(&self, id: StyleId) -> Option<u32> {
        let index = id.index();
        ((index as usize) < self.entries.len()).then_some(index)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Style> {
        self.entries.iter()
    }

    pub fn contains(&self, id: StyleId) -> bool {
        self.get(id).is_some()
    }

    fn id_for(index: u32) -> StyleId {
        StyleId::at(index)
    }
}

impl From<Vec<Style>> for StyleTable {
    fn from(entries: Vec<Style>) -> Self {
        let mut index = HashMap::with_capacity(entries.len());
        for (i, style) in entries.iter().enumerate() {
            index.entry(style.clone()).or_insert(i as u32);
        }
        Self { entries, index }
    }
}

impl From<StyleTable> for Vec<Style> {
    fn from(table: StyleTable) -> Self {
        table.entries
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Underline {
    Single,
    Double,
    SingleAccounting,
    DoubleAccounting,
}

impl Underline {
    pub fn ooxml(self) -> &'static str {
        match self {
            Underline::Single => "single",
            Underline::Double => "double",
            Underline::SingleAccounting => "singleAccounting",
            Underline::DoubleAccounting => "doubleAccounting",
        }
    }

    pub fn from_ooxml(token: &str) -> Option<Self> {
        match token {
            "single" | "" => Some(Underline::Single),
            "double" => Some(Underline::Double),
            "singleAccounting" => Some(Underline::SingleAccounting),
            "doubleAccounting" => Some(Underline::DoubleAccounting),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VertAlign {
    Superscript,
    Subscript,
}

impl VertAlign {
    pub fn ooxml(self) -> &'static str {
        match self {
            VertAlign::Superscript => "superscript",
            VertAlign::Subscript => "subscript",
        }
    }

    pub fn from_ooxml(token: &str) -> Option<Self> {
        match token {
            "superscript" => Some(VertAlign::Superscript),
            "subscript" => Some(VertAlign::Subscript),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunFont {
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<Underline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vert_align: Option<VertAlign>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_hp: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_theme: Option<ThemeTint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charset: Option<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub outline: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub shadow: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub condense: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub extend: bool,
}

impl RunFont {
    pub fn is_empty(&self) -> bool {
        *self == RunFont::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextRun {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<RunFont>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GradientStop {
    pub position_micro: i32,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_theme: Option<ThemeTint>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GradientFill {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub degree_micro: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub left_micro: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub right_micro: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub top_micro: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub bottom_micro: i32,
    pub stops: Vec<GradientStop>,
}

pub fn to_micro(value: f64) -> i32 {
    if value.is_finite() {
        (value * 1_000_000.0)
            .round()
            .clamp(i32::MIN as f64, i32::MAX as f64) as i32
    } else {
        0
    }
}

pub fn from_micro(micro: i32) -> f64 {
    f64::from(micro) / 1_000_000.0
}
